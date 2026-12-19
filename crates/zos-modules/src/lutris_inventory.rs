//! Handlers ACS d'inventaire Lutris : chemins, runners, runtimes, dépendances et détails d'un jeu.
//!
//! Lutris reste la source de vérité. Ce module ne fait que lire : `zos-lutris` ouvre `pga.db` en
//! `SQLITE_OPEN_READ_ONLY`, les fichiers YAML en lecture seule, et les illustrations sont de simples
//! chemins résolus. Aucune écriture, aucun lancement de Lutris, aucune donnée fabriquée.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Map, Value};
use zos_acs::schema::{Field, Kind};
use zos_acs::{registry, AcsError, Code};
use zos_dispatch::Handler;
use zos_lutris::{
    config, discover, discover_dependencies, discover_runners, discover_runtimes, resolve_all_art,
    ArtPath, Dependency, LutrisDetector, LutrisGame, Runner, RuntimeComponent,
};
use zos_security::AccessLevel;

use crate::lutris::discovery_to_acs;
use crate::lutris_config::ready;

const ID_FIELD: Field = Field {
    id: registry::F_LUTRIS_ID,
    kind: Kind::Int {
        min: 1,
        max: i64::MAX,
    },
    required: true,
};

const ID_SCHEMA: &[Field] = &[ID_FIELD];

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn opt_text(value: Option<&str>) -> Option<Value> {
    value
        .filter(|s| !s.is_empty())
        .map(|s| Value::String(s.to_owned()))
}

fn opt_num(value: Option<i64>) -> Option<Value> {
    value.map(Value::from)
}

/// Place une valeur seulement si elle existe réellement : aucun champ n'est inventé.
fn put(m: &mut Map<String, Value>, id: &str, value: Option<Value>) {
    if let Some(value) = value {
        m.insert(id.to_owned(), value);
    }
}

fn runner_json(r: &Runner) -> Value {
    let mut m = Map::new();
    m.insert(
        registry::F_RUNNER_NAME.to_owned(),
        Value::String(r.definition.name.clone()),
    );
    m.insert(
        registry::F_RUNNER_SOURCE.to_owned(),
        Value::String(r.definition.source.as_str().to_owned()),
    );
    m.insert(
        registry::F_RUNNER_INSTALLED.to_owned(),
        Value::Bool(r.installed),
    );
    put(
        &mut m,
        registry::F_RUNNER_VERSION,
        opt_text(r.version.as_deref()),
    );
    Value::Object(m)
}

fn runtime_json(component: &RuntimeComponent) -> Value {
    let mut m = Map::new();
    m.insert(
        registry::F_COMPONENT_NAME.to_owned(),
        Value::String(component.name.clone()),
    );
    m.insert(
        registry::F_LOCATION.to_owned(),
        Value::String(text(&component.path)),
    );
    put(
        &mut m,
        registry::F_COMPONENT_VERSION,
        opt_text(component.version.as_deref()),
    );
    Value::Object(m)
}

fn dependency_json(dep: &Dependency) -> Value {
    let mut m = Map::new();
    m.insert(
        registry::F_TOOL_NAME.to_owned(),
        Value::String(dep.name.clone()),
    );
    m.insert(
        registry::F_TOOL_AVAILABLE.to_owned(),
        Value::Bool(dep.available),
    );
    put(
        &mut m,
        registry::F_LOCATION,
        dep.path.as_deref().map(|p| Value::String(text(p))),
    );
    Value::Object(m)
}

fn art_json(art: &ArtPath) -> Value {
    let mut m = Map::new();
    m.insert(
        registry::F_ART_KIND.to_owned(),
        Value::String(art.kind.as_str().to_owned()),
    );
    m.insert(
        registry::F_ART_PATH.to_owned(),
        Value::String(text(&art.path)),
    );
    m.insert(registry::F_ART_EXISTS.to_owned(), Value::Bool(art.exists));
    Value::Object(m)
}

/// Chemins réels résolus, sans création de dossier.
fn paths_json(paths: &zos_lutris::LutrisPaths) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(
        registry::F_CONFIG_DIR.to_owned(),
        Value::String(text(&paths.config_dir)),
    );
    m.insert(
        registry::F_DATA_DIR.to_owned(),
        Value::String(text(&paths.data_dir)),
    );
    m.insert(
        registry::F_DB_PATH.to_owned(),
        Value::String(text(&paths.db_path)),
    );
    m.insert(
        registry::F_GAMES_DIR.to_owned(),
        Value::String(text(&paths.games_dir())),
    );
    m.insert(
        registry::F_COVERART_DIR.to_owned(),
        Value::String(text(&paths.coverart_dir())),
    );
    m.insert(
        registry::F_BANNERS_DIR.to_owned(),
        Value::String(text(&paths.banners_dir())),
    );
    m.insert(
        registry::F_ICONS_DIR.to_owned(),
        Value::String(text(&paths.icons_dir())),
    );
    m
}

/// Inventaire de l'installation : runners, runtimes et dépendances détectés.
pub struct LutrisInventory {
    detector: Arc<LutrisDetector>,
}

impl LutrisInventory {
    pub fn new(detector: Arc<LutrisDetector>) -> Self {
        Self { detector }
    }
}

impl Handler for LutrisInventory {
    fn op(&self) -> &'static str {
        registry::OP_LUTRIS_INVENTORY
    }

    fn level(&self) -> AccessLevel {
        AccessLevel::User
    }

    fn schema(&self) -> &'static [Field] {
        &[]
    }

    fn handle(&self, _payload: &Value) -> Result<Value, AcsError> {
        let (_, paths) = ready(&self.detector)?;
        let env = self.detector.environment();
        let runners = discover_runners(env, self.detector.command_runner(), &paths);
        let runtimes = discover_runtimes(env, &paths);
        let dependencies = discover_dependencies(env);
        Ok(Value::Object(paths_json(&paths))).map(|mut root| {
            let m = root.as_object_mut().unwrap();
            m.insert(
                registry::F_RUNNERS.to_owned(),
                Value::Array(runners.iter().map(runner_json).collect()),
            );
            m.insert(
                registry::F_RUNTIME_COMPONENTS.to_owned(),
                Value::Array(runtimes.iter().map(runtime_json).collect()),
            );
            m.insert(
                registry::F_DEPENDENCIES.to_owned(),
                Value::Array(dependencies.iter().map(dependency_json).collect()),
            );
            root
        })
    }
}

/// Détails complets d'un jeu : 23 colonnes connues, catégories, illustrations et configuration.
pub struct LutrisGameDetails {
    detector: Arc<LutrisDetector>,
}

impl LutrisGameDetails {
    pub fn new(detector: Arc<LutrisDetector>) -> Self {
        Self { detector }
    }
}

/// Construit la représentation d'un jeu. Fonction pure, testable sans serveur.
pub fn game_details_json(
    game: &LutrisGame,
    art: &[ArtPath],
    config: Option<&config::GameConfig>,
) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(registry::F_LUTRIS_ID.to_owned(), Value::from(game.id));
    m.insert(
        registry::F_TITLE.to_owned(),
        Value::String(game.name.clone()),
    );
    put(
        &mut m,
        registry::F_SORTNAME,
        opt_text(game.sortname.as_deref()),
    );
    put(
        &mut m,
        registry::F_BACKEND_REF,
        opt_text(game.slug.as_deref()),
    );
    put(
        &mut m,
        registry::F_INSTALLER_SLUG,
        opt_text(game.installer_slug.as_deref()),
    );
    put(
        &mut m,
        registry::F_PARENT_SLUG,
        opt_text(game.parent_slug.as_deref()),
    );
    put(&mut m, registry::F_RUNNER, opt_text(game.runner.as_deref()));
    put(
        &mut m,
        registry::F_LOCATION,
        opt_text(game.directory.as_deref()),
    );
    put(&mut m, registry::F_GAME_YEAR, opt_num(game.year));
    put(
        &mut m,
        registry::F_GAME_EXECUTABLE,
        opt_text(game.executable.as_deref()).or_else(|| {
            config
                .and_then(|c| c.get("game", "exe"))
                .and_then(|e| opt_text(Some(e)))
        }),
    );
    put(
        &mut m,
        registry::F_GAME_UPDATED,
        opt_text(game.updated.as_deref()),
    );
    put(&mut m, registry::F_LASTPLAYED, opt_num(game.lastplayed));
    m.insert(
        registry::F_INSTALLED.to_owned(),
        Value::Bool(game.installed),
    );
    put(&mut m, registry::F_INSTALLED_AT, opt_num(game.installed_at));
    put(
        &mut m,
        registry::F_CONFIG_PATH,
        opt_text(game.config_path.as_deref()),
    );
    put(
        &mut m,
        registry::F_PLAYTIME_HOURS,
        game.playtime_hours.filter(|h| h.is_finite()).map(|h| {
            serde_json::Number::from_f64(h)
                .map(Value::Number)
                .unwrap_or(Value::Null)
        }),
    );
    put(
        &mut m,
        registry::F_GAME_SERVICE,
        opt_text(game.service.as_deref()),
    );
    put(
        &mut m,
        registry::F_SERVICE_ID,
        opt_text(game.service_id.as_deref()),
    );
    put(
        &mut m,
        registry::F_DISCORD_ID,
        opt_text(game.discord_id.as_deref()),
    );
    m.insert(
        registry::F_CATEGORIES.to_owned(),
        Value::Array(
            game.categories
                .iter()
                .map(|c| Value::String(c.clone()))
                .collect(),
        ),
    );
    m.insert(
        registry::F_IS_HIDDEN.to_owned(),
        Value::Bool(game.is_hidden()),
    );
    m.insert(
        registry::F_IS_FAVORITE.to_owned(),
        Value::Bool(game.is_favorite()),
    );
    m.insert(
        registry::F_ART.to_owned(),
        Value::Array(art.iter().map(art_json).collect()),
    );
    if let Some(cfg) = config {
        let mut sections = Map::new();
        for name in cfg.sections() {
            let mut keys = Map::new();
            for (key, value) in cfg.section(name).unwrap_or_default() {
                keys.insert(key.clone(), Value::String(value.clone()));
            }
            sections.insert(name.to_owned(), Value::Object(keys));
        }
        for (section, key, values) in cfg.mappings() {
            if let Some(Value::Object(keys)) = sections.get_mut(section) {
                let mut table = Map::new();
                for (subkey, value) in values {
                    table.insert(subkey.clone(), Value::String(value.clone()));
                }
                keys.insert(key.clone(), Value::Object(table));
            }
        }
        m.insert(registry::F_SECTIONS.to_owned(), Value::Object(sections));
    }
    m
}

impl Handler for LutrisGameDetails {
    fn op(&self) -> &'static str {
        registry::OP_LUTRIS_GAME_DETAILS
    }

    fn level(&self) -> AccessLevel {
        AccessLevel::User
    }

    fn schema(&self) -> &'static [Field] {
        ID_SCHEMA
    }

    fn handle(&self, payload: &Value) -> Result<Value, AcsError> {
        let id = payload
            .get(registry::F_LUTRIS_ID)
            .and_then(Value::as_i64)
            .ok_or_else(|| AcsError::new(Code::BadRequest, "identifiant Lutris absent"))?;
        let (_, paths) = ready(&self.detector)?;
        let game = discover(&paths.db_path)
            .map_err(discovery_to_acs)?
            .into_iter()
            .find(|g| g.id == id)
            .ok_or_else(|| AcsError::new(Code::NotFound, format!("jeu {id} absent")))?;
        let env = self.detector.environment();
        let art = game
            .slug
            .as_deref()
            .map(|slug| resolve_all_art(env, &paths, slug))
            .unwrap_or_default();
        let config = game
            .config_path
            .as_deref()
            .and_then(|configpath| config::config_path(&paths, configpath).ok())
            .and_then(|file| config::read(env, &file).ok());
        Ok(Value::Object(game_details_json(
            &game,
            &art,
            config.as_ref(),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use zos_acs::{Request, PROTOCOL_VERSION};
    use zos_dispatch::{Dispatcher, Session};
    use zos_lutris::fakes::{FakeEnv, FakeRunner};

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    fn frame(op: &str, payload: Value) -> String {
        serde_json::to_string(&Request {
            version: PROTOCOL_VERSION,
            op: op.to_owned(),
            request_id: "inventaire-1".into(),
            sequence: 1,
            timestamp: now(),
            payload,
        })
        .unwrap()
    }

    fn detector(env: FakeEnv, runner: FakeRunner) -> Arc<LutrisDetector> {
        Arc::new(LutrisDetector::new(Box::new(env), Box::new(runner)))
    }

    fn available(runner: FakeRunner) -> FakeRunner {
        runner.respond(
            "pacman -Qo",
            0,
            "/usr/bin/lutris is owned by lutris 0.5.23-2\n",
        )
    }

    fn base_env() -> FakeEnv {
        let mut env = FakeEnv {
            path_dirs: vec![PathBuf::from("/usr/bin")],
            os_release: Some("ID=arch\n".into()),
            vars: [
                ("HOME".to_owned(), "/home/u".to_owned()),
                (
                    "XDG_DATA_HOME".to_owned(),
                    "/home/u/.local/share".to_owned(),
                ),
            ]
            .into_iter()
            .collect(),
            ..FakeEnv::default()
        };
        env.executables.insert(
            PathBuf::from("/usr/bin/lutris"),
            PathBuf::from("/usr/bin/lutris"),
        );
        env.executables.insert(
            PathBuf::from("/usr/bin/wine"),
            PathBuf::from("/usr/bin/wine"),
        );
        env
    }

    #[test]
    fn inventaire_par_protocole_avec_niveau_user() {
        let env = base_env()
            .with_entries(
                "/usr/lib/python3/dist-packages/lutris/runners",
                &["wine.py", "linux.py"],
            )
            .with_entries("/usr/share/lutris/json", &["86box.json"])
            .with_file("/usr/share/lutris/json/86box.json", r#"{"name":"86box"}"#)
            .with_entries("/home/u/.local/share/lutris/runtime", &["dxvk"])
            .with_entries("/home/u/.local/share/lutris/runtime/dxvk", &["v2.6.2"]);
        let runner = available(FakeRunner::new()).respond("wine --version", 0, "wine-11.0\n");
        let d = detector(env, runner);
        let mut dispatcher = Dispatcher::new();
        dispatcher
            .register(Box::new(LutrisInventory::new(d)))
            .unwrap();
        let mut session = Session::new(AccessLevel::User);
        let response = dispatcher.handle_frame(
            &frame(registry::OP_LUTRIS_INVENTORY, Value::Null),
            &mut session,
            now(),
        );
        assert_eq!(response.code, registry::C_OK);
        let data = response.data.as_object().unwrap();
        let runners = data[registry::F_RUNNERS].as_array().unwrap();
        assert_eq!(runners.len(), 3);
        let wine = runners
            .iter()
            .find(|r| r[registry::F_RUNNER_NAME] == json!("wine"))
            .unwrap();
        assert_eq!(wine[registry::F_RUNNER_INSTALLED], json!(true));
        assert_eq!(wine[registry::F_RUNNER_VERSION], json!("wine-11.0"));
        let runtimes = data[registry::F_RUNTIME_COMPONENTS].as_array().unwrap();
        assert_eq!(runtimes[0][registry::F_COMPONENT_VERSION], json!("v2.6.2"));
        let deps = data[registry::F_DEPENDENCIES].as_array().unwrap();
        assert!(deps
            .iter()
            .any(|d| d[registry::F_TOOL_NAME] == json!("wine")
                && d[registry::F_TOOL_AVAILABLE] == json!(true)));
        assert_eq!(
            data[registry::F_DB_PATH],
            json!("/home/u/.local/share/lutris/pga.db")
        );
    }

    #[test]
    fn details_complets_d_un_jeu_sur_base_sqlite_synthetique() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let mut root = std::env::temp_dir();
        root.push(format!("zos-inventaire-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let lutris_dir = root.join("lutris");
        fs::create_dir_all(&lutris_dir).unwrap();
        let db = lutris_dir.join("pga.db");
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE games (
                id INTEGER PRIMARY KEY, name TEXT, sortname TEXT, slug TEXT,
                installer_slug TEXT, parent_slug TEXT, platform TEXT, runner TEXT,
                executable TEXT, directory TEXT, updated TEXT, lastplayed INTEGER,
                installed INTEGER, installed_at INTEGER, year INTEGER, configpath TEXT,
                has_custom_banner INTEGER, has_custom_icon INTEGER,
                has_custom_coverart_big INTEGER, playtime REAL, service TEXT,
                service_id TEXT, discord_id TEXT);
             CREATE TABLE categories (id INTEGER PRIMARY KEY, name TEXT UNIQUE);
             CREATE TABLE games_categories (game_id INTEGER, category_id INTEGER);
             INSERT INTO games VALUES (
                7, 'Celeste', 'tri', 'celeste', 'install-celeste', NULL, 'Windows', 'wine',
                NULL, '/games/celeste', '2026-01-02', 1700000000, 1, 1699999000, 2018,
                'celeste-1700000000', 0, 0, 1, 12.5, 'gog', '123', 'discord-7');
             INSERT INTO categories VALUES (1, '.hidden'), (2, 'favorite');
             INSERT INTO games_categories VALUES (7, 1);",
        )
        .unwrap();
        drop(conn);

        let root_text = root.to_string_lossy().into_owned();
        let config_path = lutris_dir.join("games/celeste-1700000000.yml");
        let cover_path = lutris_dir.join("coverart/celeste.png");
        let mut env = base_env();
        env.vars.insert("XDG_DATA_HOME".to_owned(), root_text);
        env.files.insert(
            config_path,
            "game:\n  exe: /games/celeste.exe\nsystem:\n  env:\n    DXVK_HUD: fps\nwine:\n  version: ge-proton\n  overrides:\n    dxvk: native\n".to_owned(),
        );
        env.files.insert(cover_path, "image".to_owned());
        let d = detector(env, available(FakeRunner::new()));
        let mut dispatcher = Dispatcher::new();
        dispatcher
            .register(Box::new(LutrisGameDetails::new(d)))
            .unwrap();
        let mut session = Session::new(AccessLevel::User);
        let response = dispatcher.handle_frame(
            &frame(
                registry::OP_LUTRIS_GAME_DETAILS,
                json!({ registry::F_LUTRIS_ID: 7 }),
            ),
            &mut session,
            now(),
        );
        assert_eq!(
            response.code,
            registry::C_OK,
            "code={} erreur={:?}",
            response.code,
            response.error
        );
        let data = response.data.as_object().unwrap();
        assert_eq!(data[registry::F_TITLE], json!("Celeste"));
        assert_eq!(data[registry::F_SORTNAME], json!("tri"));
        assert_eq!(data[registry::F_GAME_YEAR], json!(2018));
        assert_eq!(data[registry::F_LASTPLAYED], json!(1700000000));
        assert_eq!(data[registry::F_INSTALLED_AT], json!(1699999000));
        assert_eq!(data[registry::F_PLAYTIME_HOURS], json!(12.5));
        assert_eq!(data[registry::F_GAME_SERVICE], json!("gog"));
        assert_eq!(data[registry::F_SERVICE_ID], json!("123"));
        assert_eq!(data[registry::F_DISCORD_ID], json!("discord-7"));
        assert_eq!(data[registry::F_IS_HIDDEN], json!(true));
        assert_eq!(data[registry::F_IS_FAVORITE], json!(false));
        assert_eq!(data[registry::F_CATEGORIES], json!([".hidden"]));
        assert_eq!(
            data[registry::F_GAME_EXECUTABLE],
            json!("/games/celeste.exe")
        );
        let art = data[registry::F_ART].as_array().unwrap();
        assert_eq!(art.len(), 3);
        assert_eq!(art[0][registry::F_ART_EXISTS], json!(true));
        assert_eq!(art[0][registry::F_ART_KIND], json!("coverart"));
        let sections = data[registry::F_SECTIONS].as_object().unwrap();
        assert_eq!(sections["wine"]["overrides"]["dxvk"], json!("native"));
        assert_eq!(sections["system"]["env"]["DXVK_HUD"], json!("fps"));

        let mut other_session = Session::new(AccessLevel::User);
        let missing = dispatcher.handle_frame(
            &frame(
                registry::OP_LUTRIS_GAME_DETAILS,
                json!({ registry::F_LUTRIS_ID: 999 }),
            ),
            &mut other_session,
            now(),
        );
        assert_eq!(missing.code, registry::C_NOT_FOUND);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn schema_refuse_champ_inconnu_et_niveau_public_refuse() {
        let d = detector(base_env(), available(FakeRunner::new()));
        let mut dispatcher = Dispatcher::new();
        dispatcher
            .register(Box::new(LutrisInventory::new(d)))
            .unwrap();
        let mut user = Session::new(AccessLevel::User);
        let bad = dispatcher.handle_frame(
            &frame(registry::OP_LUTRIS_INVENTORY, json!({"NOTANID": 1})),
            &mut user,
            now(),
        );
        assert_eq!(bad.code, registry::C_BAD_REQUEST);
        let mut public = Session::new(AccessLevel::Public);
        let denied = dispatcher.handle_frame(
            &frame(registry::OP_LUTRIS_INVENTORY, Value::Null),
            &mut public,
            now(),
        );
        assert_ne!(denied.code, registry::C_OK);
    }
}
