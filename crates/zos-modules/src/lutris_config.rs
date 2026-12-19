//! Handlers ACS de la configuration native d'un jeu Lutris : lecture des sections, modification
//! d'une seule clé, renommage.
//!
//! Toute la logique disque reste dans `zos-lutris` (`config`, `discovery`). Ce module ne fait que
//! valider les paramètres, appliquer le niveau d'accès, vérifier que Lutris est disponible et
//! traduire les erreurs en codes ACS.
//!
//! Règles tenues ici :
//! - une écriture (`SET`, `RENAME`) est refusée si une instance Lutris du même uid tourne ;
//! - une opération `SET` ne touche qu'une seule clé ; une valeur absente supprime la clé ;
//! - aucun fichier ni aucune ligne de `pga.db` n'est créé pour un jeu qui n'existe pas.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Map, Value};
use zos_acs::schema::{Field, Kind};
use zos_acs::{registry, AcsError, Code};
use zos_dispatch::Handler;
use zos_lutris::{
    config, discover, rename_game, ConfigError, GameConfig, LutrisDetector, LutrisGame,
    LutrisPaths, LutrisState, ProcTable,
};
use zos_security::AccessLevel;

use crate::lutris::discovery_to_acs;

const ID_FIELD: Field = Field {
    id: registry::F_LUTRIS_ID,
    kind: Kind::Int {
        min: 1,
        max: i64::MAX,
    },
    required: true,
};

const ID_SCHEMA: &[Field] = &[ID_FIELD];

const SET_SCHEMA: &[Field] = &[
    ID_FIELD,
    Field {
        id: registry::F_SECTION,
        kind: Kind::Text { max_len: 64 },
        required: true,
    },
    Field {
        id: registry::F_CONFIG_KEY,
        kind: Kind::Text { max_len: 64 },
        required: true,
    },
    // Absent : la clé est supprimée. Le schéma refuse une chaîne vide, donc « supprimer » ne
    // peut pas être confondu avec « écrire une valeur vide ».
    Field {
        id: registry::F_CONFIG_VALUE,
        kind: Kind::Text { max_len: 2048 },
        required: false,
    },
];

const RENAME_SCHEMA: &[Field] = &[
    ID_FIELD,
    Field {
        id: registry::F_TITLE,
        kind: Kind::Text { max_len: 255 },
        required: true,
    },
];

/// Traduit une erreur de configuration en erreur de protocole. Aucun cas n'est réparé.
pub fn config_to_acs(e: ConfigError) -> AcsError {
    let code = match &e {
        ConfigError::Missing => Code::NotFound,
        ConfigError::InvalidPath(_)
        | ConfigError::SectionInvalid(_)
        | ConfigError::KeyInvalid(_)
        | ConfigError::ValueInvalid(_) => Code::BadRequest,
        ConfigError::LutrisRunning(_) => Code::InvalidState,
        ConfigError::Unreadable(_) | ConfigError::WriteFailed(_) | ConfigError::ExistingChanged => {
            Code::BackendError
        }
    };
    AcsError::new(code, format!("{} ({})", e, e.code()))
}

fn game_id(payload: &Value) -> Result<i64, AcsError> {
    payload
        .get(registry::F_LUTRIS_ID)
        .and_then(Value::as_i64)
        .ok_or_else(|| AcsError::new(Code::BadRequest, "champ identifiant Lutris absent"))
}

fn str_field<'a>(payload: &'a Value, id: &str) -> Result<&'a str, AcsError> {
    payload
        .get(id)
        .and_then(Value::as_str)
        .ok_or_else(|| AcsError::new(Code::BadRequest, format!("champ {id} absent")))
}

/// Exige l'état `Available` et renvoie le binaire détecté et les chemins résolus.
pub fn ready(detector: &LutrisDetector) -> Result<(PathBuf, LutrisPaths), AcsError> {
    let report = detector.detect();
    let binary = match report.state {
        LutrisState::Available(install) => install.binary,
        other => {
            return Err(AcsError::new(
                Code::BackendError,
                format!("Lutris non disponible : {}", other.name()),
            ))
        }
    };
    let paths = detector.paths().ok_or_else(|| {
        AcsError::new(
            Code::BackendError,
            "répertoire de données Lutris indéterminable (HOME absent)",
        )
    })?;
    Ok((binary, paths))
}

/// Lit la ligne du jeu dans `pga.db`. Un identifiant absent est une erreur explicite.
fn find_game(paths: &LutrisPaths, id: i64) -> Result<LutrisGame, AcsError> {
    let games = discover(&paths.db_path).map_err(discovery_to_acs)?;
    games.into_iter().find(|g| g.id == id).ok_or_else(|| {
        AcsError::new(
            Code::NotFound,
            format!("jeu {id} absent de la bibliothèque Lutris"),
        )
    })
}

/// Chemin du fichier natif. Un jeu sans `configpath` n'a pas de configuration : erreur d'état.
fn config_file(paths: &LutrisPaths, game: &LutrisGame) -> Result<PathBuf, AcsError> {
    let configpath = game.config_path.as_deref().ok_or_else(|| {
        AcsError::new(
            Code::InvalidState,
            format!(
                "jeu {} sans configpath : aucune configuration native",
                game.id
            ),
        )
    })?;
    config::config_path(paths, configpath).map_err(config_to_acs)
}

/// Refuse l'écriture si une instance Lutris du même utilisateur tourne.
fn guard_running(binary: &std::path::Path) -> Result<(), AcsError> {
    config::refuse_if_lutris_runs(&ProcTable::system(), binary, std::process::id())
        .map_err(config_to_acs)
}

/// Représentation protocolaire du fichier : sections et clés scalaires.
pub fn config_json(id: i64, game: &LutrisGame, cfg: &GameConfig) -> Map<String, Value> {
    let mut sections = Map::new();
    for name in cfg.sections() {
        let mut keys = Map::new();
        for (key, value) in cfg.section(name).unwrap_or_default() {
            keys.insert(key.clone(), Value::String(value.clone()));
        }
        sections.insert(name.to_owned(), Value::Object(keys));
    }
    // Une table imbriquée (`env`, `overrides`) est exposée comme objet : les valeurs scalaires
    // restent inchangées, aucune clé absente n'est fabriquée.
    for (section, key, values) in cfg.mappings() {
        if let Some(Value::Object(keys)) = sections.get_mut(section) {
            let mut table = Map::new();
            for (subkey, value) in values {
                table.insert(subkey.clone(), Value::String(value.clone()));
            }
            keys.insert(key.clone(), Value::Object(table));
        }
    }
    let mut m = Map::new();
    m.insert(registry::F_LUTRIS_ID.to_owned(), Value::from(id));
    if let Some(configpath) = &game.config_path {
        m.insert(
            registry::F_CONFIG_PATH.to_owned(),
            Value::String(configpath.clone()),
        );
    }
    m.insert(registry::F_SECTIONS.to_owned(), Value::Object(sections));
    m
}

/// Lecture seule du fichier de jeu.
pub struct LutrisGameConfig {
    detector: Arc<LutrisDetector>,
}

impl LutrisGameConfig {
    pub fn new(detector: Arc<LutrisDetector>) -> Self {
        Self { detector }
    }
}

impl Handler for LutrisGameConfig {
    fn op(&self) -> &'static str {
        registry::OP_LUTRIS_GAME_CONFIG
    }

    fn level(&self) -> AccessLevel {
        AccessLevel::User
    }

    fn schema(&self) -> &'static [Field] {
        ID_SCHEMA
    }

    fn handle(&self, payload: &Value) -> Result<Value, AcsError> {
        let id = game_id(payload)?;
        let (_, paths) = ready(&self.detector)?;
        let game = find_game(&paths, id)?;
        let file = config_file(&paths, &game)?;
        let cfg = config::read(self.detector.environment(), &file).map_err(config_to_acs)?;
        Ok(Value::Object(config_json(id, &game, &cfg)))
    }
}

/// Modification d'une seule clé, ou suppression si la valeur est absente.
pub struct LutrisGameConfigSet {
    detector: Arc<LutrisDetector>,
}

impl LutrisGameConfigSet {
    pub fn new(detector: Arc<LutrisDetector>) -> Self {
        Self { detector }
    }
}

impl Handler for LutrisGameConfigSet {
    fn op(&self) -> &'static str {
        registry::OP_LUTRIS_GAME_CONFIG_SET
    }

    fn level(&self) -> AccessLevel {
        AccessLevel::User
    }

    fn schema(&self) -> &'static [Field] {
        SET_SCHEMA
    }

    fn handle(&self, payload: &Value) -> Result<Value, AcsError> {
        let id = game_id(payload)?;
        let section = str_field(payload, registry::F_SECTION)?;
        let key = str_field(payload, registry::F_CONFIG_KEY)?;
        let value = payload
            .get(registry::F_CONFIG_VALUE)
            .and_then(Value::as_str);
        let (binary, paths) = ready(&self.detector)?;
        let game = find_game(&paths, id)?;
        let file = config_file(&paths, &game)?;
        guard_running(&binary)?;
        let cfg = config::set_key(self.detector.environment(), &file, section, key, value)
            .map_err(config_to_acs)?;
        Ok(Value::Object(config_json(id, &game, &cfg)))
    }
}

/// Renommage du jeu : `UPDATE games SET name`. Rien d'autre n'est modifié.
pub struct LutrisGameRename {
    detector: Arc<LutrisDetector>,
}

impl LutrisGameRename {
    pub fn new(detector: Arc<LutrisDetector>) -> Self {
        Self { detector }
    }
}

impl Handler for LutrisGameRename {
    fn op(&self) -> &'static str {
        registry::OP_LUTRIS_GAME_RENAME
    }

    fn level(&self) -> AccessLevel {
        AccessLevel::User
    }

    fn schema(&self) -> &'static [Field] {
        RENAME_SCHEMA
    }

    fn handle(&self, payload: &Value) -> Result<Value, AcsError> {
        let id = game_id(payload)?;
        let title = str_field(payload, registry::F_TITLE)?.trim();
        if title.is_empty() {
            return Err(AcsError::new(Code::BadRequest, "nom de jeu vide"));
        }
        let (binary, paths) = ready(&self.detector)?;
        // Le jeu doit exister avant toute écriture : `rename_game` refuse un identifiant absent,
        // mais un message « introuvable » vaut mieux qu'une erreur de requête.
        find_game(&paths, id)?;
        guard_running(&binary)?;
        rename_game(&paths.db_path, id, title).map_err(discovery_to_acs)?;
        let mut m = Map::new();
        m.insert(registry::F_LUTRIS_ID.to_owned(), Value::from(id));
        m.insert(
            registry::F_TITLE.to_owned(),
            Value::String(title.to_owned()),
        );
        Ok(Value::Object(m))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    use rusqlite::Connection;
    use serde_json::json;
    use zos_acs::{Request, PROTOCOL_VERSION};
    use zos_dispatch::{Dispatcher, Session};
    use zos_lutris::fakes::{FakeEnv, FakeRunner};

    const YAML: &str = r#"game:
  exe: /games/celeste.exe
  args: "--fullscreen"
  # conservé
system:
  env:
    DXVK_HUD: fps
wine:
  version: staging-9.0
"#;

    /// Répertoire isolé : aucune donnée utilisateur n'est lue ni écrite.
    fn fixture(name: &str, rows: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        dir.push(format!("zos-lutris-config-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = dir.join("pga.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT, slug TEXT, runner TEXT,
                installed INTEGER, configpath TEXT);",
        )
        .unwrap();
        conn.execute_batch(rows).unwrap();
        drop(conn);
        dir
    }

    fn detector(dir: &Path) -> Arc<LutrisDetector> {
        let mut env = FakeEnv {
            path_dirs: vec![PathBuf::from("/usr/bin")],
            os_release: Some("ID=arch\n".into()),
            ..FakeEnv::default()
        };
        env.executables.insert(
            PathBuf::from("/usr/bin/lutris"),
            PathBuf::from("/usr/bin/lutris"),
        );
        let env = env
            .with_var("HOME", "/home/u")
            .with_dir("/home/u/.config/lutris")
            .with_file(
                "/home/u/.config/lutris/lutris.conf",
                &format!("[lutris]\npga_path = {}\n", dir.join("pga.db").display()),
            )
            .with_file("/home/u/.config/lutris/games/celeste-1.yml", YAML);
        let runner = FakeRunner::new().respond(
            "pacman -Qo",
            0,
            "/usr/bin/lutris is owned by lutris 0.5.23-1\n",
        );
        Arc::new(LutrisDetector::new(Box::new(env), Box::new(runner)))
    }

    fn dispatcher(det: Arc<LutrisDetector>) -> Dispatcher {
        let mut d = Dispatcher::new();
        d.register(Box::new(LutrisGameConfig::new(det.clone())))
            .unwrap();
        d.register(Box::new(LutrisGameConfigSet::new(det.clone())))
            .unwrap();
        d.register(Box::new(LutrisGameRename::new(det))).unwrap();
        d
    }

    fn call(d: &Dispatcher, op: &str, payload: Value) -> zos_acs::Response {
        let req = Request {
            version: PROTOCOL_VERSION,
            op: op.to_owned(),
            request_id: "lutris-config-1".into(),
            sequence: 1,
            timestamp: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            payload,
        };
        let frame = serde_json::to_string(&req).unwrap();
        let mut session = Session::new(AccessLevel::User);
        d.handle_frame(&frame, &mut session, req.timestamp)
    }

    fn installed_row() -> &'static str {
        "INSERT INTO games (id, name, slug, runner, installed, configpath)
         VALUES (7, 'Celeste', 'celeste', 'wine', 1, 'celeste-1');"
    }

    #[test]
    fn lecture_du_fichier_natif() {
        let dir = fixture("lecture", installed_row());
        let d = dispatcher(detector(&dir));
        let r = call(
            &d,
            registry::OP_LUTRIS_GAME_CONFIG,
            json!({ registry::F_LUTRIS_ID: 7 }),
        );
        assert_eq!(r.code, registry::C_OK, "{:?}", r.error);
        assert_eq!(r.data[registry::F_LUTRIS_ID], 7);
        assert_eq!(r.data[registry::F_CONFIG_PATH], "celeste-1");
        let sections = r.data[registry::F_SECTIONS].as_object().unwrap();
        assert_eq!(sections["game"]["exe"], "/games/celeste.exe");
        assert_eq!(sections["game"]["args"], "--fullscreen");
        assert_eq!(sections["wine"]["version"], "staging-9.0");
        // Clé imbriquée : la valeur scalaire de `env` est vide, le contenu n'est pas inventé.
        assert_eq!(sections["system"]["env"], "");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn modification_puis_suppression_d_une_cle() {
        let dir = fixture("ecriture", installed_row());
        let d = dispatcher(detector(&dir));
        let r = call(
            &d,
            registry::OP_LUTRIS_GAME_CONFIG_SET,
            json!({
                registry::F_LUTRIS_ID: 7,
                registry::F_SECTION: "game",
                registry::F_CONFIG_KEY: "args",
                registry::F_CONFIG_VALUE: "--windowed",
            }),
        );
        assert_eq!(r.code, registry::C_OK, "{:?}", r.error);
        assert_eq!(r.data[registry::F_SECTIONS]["game"]["args"], "--windowed");
        // Les autres clés et les valeurs imbriquées sont conservées.
        assert_eq!(
            r.data[registry::F_SECTIONS]["game"]["exe"],
            "/games/celeste.exe"
        );
        assert_eq!(
            r.data[registry::F_SECTIONS]["wine"]["version"],
            "staging-9.0"
        );

        // Valeur absente : la clé est supprimée, la section reste.
        let r = call(
            &d,
            registry::OP_LUTRIS_GAME_CONFIG_SET,
            json!({
                registry::F_LUTRIS_ID: 7,
                registry::F_SECTION: "game",
                registry::F_CONFIG_KEY: "args",
            }),
        );
        assert_eq!(r.code, registry::C_OK, "{:?}", r.error);
        assert!(r.data[registry::F_SECTIONS]["game"].get("args").is_none());
        assert_eq!(
            r.data[registry::F_SECTIONS]["game"]["exe"],
            "/games/celeste.exe"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn noms_refuses_avant_toute_ecriture() {
        let dir = fixture("refus", installed_row());
        let d = dispatcher(detector(&dir));
        for (section, key) in [("../x", "exe"), ("game", "a b"), ("Game", "exe")] {
            let r = call(
                &d,
                registry::OP_LUTRIS_GAME_CONFIG_SET,
                json!({
                    registry::F_LUTRIS_ID: 7,
                    registry::F_SECTION: section,
                    registry::F_CONFIG_KEY: key,
                    registry::F_CONFIG_VALUE: "x",
                }),
            );
            assert_eq!(r.code, registry::C_BAD_REQUEST, "{section}/{key}");
        }
        // Le fichier n'a pas changé : la lecture renvoie le contenu d'origine.
        let r = call(
            &d,
            registry::OP_LUTRIS_GAME_CONFIG,
            json!({ registry::F_LUTRIS_ID: 7 }),
        );
        assert_eq!(r.data[registry::F_SECTIONS]["game"]["args"], "--fullscreen");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn jeu_absent_et_jeu_sans_configpath() {
        let dir = fixture(
            "absents",
            "INSERT INTO games (id, name, installed, configpath) VALUES (8, 'Sans config', 0, NULL);",
        );
        let d = dispatcher(detector(&dir));
        let r = call(
            &d,
            registry::OP_LUTRIS_GAME_CONFIG,
            json!({ registry::F_LUTRIS_ID: 99 }),
        );
        assert_eq!(r.code, registry::C_NOT_FOUND, "{:?}", r.error);
        let r = call(
            &d,
            registry::OP_LUTRIS_GAME_CONFIG,
            json!({ registry::F_LUTRIS_ID: 8 }),
        );
        assert_eq!(r.code, registry::C_INVALID_STATE, "{:?}", r.error);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fichier_natif_absent_signale() {
        let dir = fixture(
            "fichier-absent",
            "INSERT INTO games (id, name, installed, configpath) VALUES (9, 'Vide', 1, 'vide-1');",
        );
        let d = dispatcher(detector(&dir));
        let r = call(
            &d,
            registry::OP_LUTRIS_GAME_CONFIG,
            json!({ registry::F_LUTRIS_ID: 9 }),
        );
        assert_eq!(r.code, registry::C_NOT_FOUND, "{:?}", r.error);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn renommage_change_uniquement_le_nom() {
        let dir = fixture("renommage", installed_row());
        let d = dispatcher(detector(&dir));
        let r = call(
            &d,
            registry::OP_LUTRIS_GAME_RENAME,
            json!({ registry::F_LUTRIS_ID: 7, registry::F_TITLE: "  Celeste Classic  " }),
        );
        assert_eq!(r.code, registry::C_OK, "{:?}", r.error);
        assert_eq!(r.data[registry::F_TITLE], "Celeste Classic");
        let conn = Connection::open(dir.join("pga.db")).unwrap();
        let (name, configpath, installed): (String, String, i64) = conn
            .query_row(
                "SELECT name, configpath, installed FROM games WHERE id = 7",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(name, "Celeste Classic");
        assert_eq!(configpath, "celeste-1");
        assert_eq!(installed, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn renommage_d_un_jeu_absent_refuse() {
        let dir = fixture("renommage-absent", installed_row());
        let d = dispatcher(detector(&dir));
        let r = call(
            &d,
            registry::OP_LUTRIS_GAME_RENAME,
            json!({ registry::F_LUTRIS_ID: 99, registry::F_TITLE: "X" }),
        );
        assert_eq!(r.code, registry::C_NOT_FOUND, "{:?}", r.error);
        let _ = fs::remove_dir_all(&dir);
    }
}
