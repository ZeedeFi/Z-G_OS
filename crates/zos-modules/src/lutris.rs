//! Handler ACS de l'état Lutris. Lecture seule : aucune base, aucune commande Lutris, aucune écriture.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value};
use zos_acs::schema::Field;
use zos_acs::{registry, AcsError, Code};
use zos_dispatch::Handler;
use zos_games::{BackendError, Game, GameBackend, LaunchedProcess};
use zos_lutris::{
    child_environment, discover, parse_game_ref, run_game_uri, DetectionReport, DiscoveryError,
    LutrisDetector, LutrisGame, LutrisProcess, LutrisState, ProcTable,
};
use zos_security::AccessLevel;

pub struct LutrisStatus {
    detector: Arc<LutrisDetector>,
}

impl LutrisStatus {
    pub fn new(detector: Arc<LutrisDetector>) -> Self {
        Self { detector }
    }
}

impl Handler for LutrisStatus {
    fn op(&self) -> &'static str {
        registry::OP_LUTRIS_STATUS
    }

    fn level(&self) -> AccessLevel {
        AccessLevel::User
    }

    fn schema(&self) -> &'static [Field] {
        &[]
    }

    fn handle(&self, _payload: &Value) -> Result<Value, AcsError> {
        Ok(Value::Object(report_json(&self.detector.detect())))
    }
}

fn put(m: &mut Map<String, Value>, id: &str, value: impl Into<Value>) {
    m.insert(id.to_owned(), value.into());
}

/// Représentation protocolaire du rapport. Seuls les champs connus sont présents.
pub fn report_json(report: &DetectionReport) -> Map<String, Value> {
    let mut m = Map::new();
    put(&mut m, registry::F_LUTRIS_STATE, report.state.name());
    if let Some(id) = &report.distribution_id {
        put(&mut m, registry::F_DISTRIBUTION, id.as_str());
    }
    if let Some(path) = &report.binary_path {
        put(&mut m, registry::F_BINARY_PATH, path_text(path));
    }
    match &report.state {
        LutrisState::UnsupportedInstallType { kind } => {
            put(&mut m, registry::F_INSTALL_KIND, kind.as_str());
        }
        LutrisState::UnsupportedPackage { name } => {
            put(&mut m, registry::F_PACKAGE_NAME, name.as_str());
        }
        LutrisState::UnvalidatedVersion { version } => {
            put(&mut m, registry::F_PACKAGE_VERSION, version.as_str());
        }
        LutrisState::Available(install) => {
            let pkg = &install.package;
            put(&mut m, registry::F_INSTALL_KIND, "SystemPackage");
            put(&mut m, registry::F_PACKAGE_MANAGER, pkg.manager.as_str());
            put(&mut m, registry::F_PACKAGE_NAME, pkg.name.as_str());
            put(&mut m, registry::F_PACKAGE_VERSION, pkg.version.as_str());
            put(&mut m, registry::F_UPSTREAM_VERSION, pkg.upstream.as_str());
        }
        // Les états de base de données sont produits par les étapes suivantes.
        LutrisState::NotInstalled
        | LutrisState::DatabaseMissing
        | LutrisState::DatabaseLocked
        | LutrisState::SchemaUnknown { .. } => {}
    }
    m
}

/// Liste des jeux Lutris, lue dans `pga.db` en lecture seule. Aucune écriture, aucun lancement.
///
/// Refus explicite si l'installation n'est pas dans l'état `Available` : un état de détection
/// (Flatpak, version non validée, etc.) n'est jamais contourné par la découverte.
pub struct LutrisGames {
    detector: Arc<LutrisDetector>,
}

impl LutrisGames {
    pub fn new(detector: Arc<LutrisDetector>) -> Self {
        Self { detector }
    }
}

impl Handler for LutrisGames {
    fn op(&self) -> &'static str {
        registry::OP_LUTRIS_GAMES
    }

    fn level(&self) -> AccessLevel {
        AccessLevel::User
    }

    fn schema(&self) -> &'static [Field] {
        &[]
    }

    fn handle(&self, _payload: &Value) -> Result<Value, AcsError> {
        let report = self.detector.detect();
        if !matches!(report.state, LutrisState::Available(_)) {
            return Err(AcsError::new(
                Code::BackendError,
                format!("Lutris non disponible : {}", report.state.name()),
            ));
        }
        let paths = self.detector.paths().ok_or_else(|| {
            AcsError::new(
                Code::BackendError,
                "répertoire de données Lutris indéterminable (HOME absent)",
            )
        })?;
        let games = discover(&paths.db_path).map_err(discovery_to_acs)?;
        let list: Vec<Value> = games.iter().map(lutris_game_json).collect();
        let mut data = Map::new();
        put(&mut data, registry::F_GAMES, Value::Array(list));
        Ok(Value::Object(data))
    }
}

/// Représentation protocolaire d'un jeu Lutris. `F_LUTRIS_ID` est l'identité ; `F_BACKEND_REF`
/// porte le slug pour l'affichage seulement, car il n'est pas unique dans Lutris.
pub fn lutris_game_json(g: &LutrisGame) -> Value {
    let mut m = Map::new();
    put(&mut m, registry::F_LUTRIS_ID, g.id);
    put(&mut m, registry::F_BACKEND, "lutris");
    put(&mut m, registry::F_TITLE, g.name.as_str());
    put(&mut m, registry::F_INSTALLED, g.installed);
    if let Some(slug) = &g.slug {
        put(&mut m, registry::F_BACKEND_REF, slug.as_str());
    }
    if let Some(runner) = &g.runner {
        put(&mut m, registry::F_RUNNER, runner.as_str());
    }
    if let Some(cfg) = &g.config_path {
        put(&mut m, registry::F_CONFIG_PATH, cfg.as_str());
    }
    if let Some(dir) = &g.directory {
        put(&mut m, registry::F_LOCATION, dir.as_str());
    }
    Value::Object(m)
}

/// Traduit une erreur de découverte en erreur de protocole. Aucun cas n'est réparé.
pub fn discovery_to_acs(e: DiscoveryError) -> AcsError {
    AcsError::new(Code::BackendError, format!("{} ({})", e, e.code()))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use serde_json::json;
    use zos_acs::{Request, PROTOCOL_VERSION};
    use zos_dispatch::{Dispatcher, Session};
    use zos_lutris::fakes::{FakeEnv, FakeRunner};

    fn detector_with(runner: FakeRunner) -> Arc<LutrisDetector> {
        let mut env = FakeEnv {
            path_dirs: vec![PathBuf::from("/usr/bin")],
            os_release: Some("ID=arch\n".into()),
            ..FakeEnv::default()
        };
        env.executables.insert(
            PathBuf::from("/usr/bin/lutris"),
            PathBuf::from("/usr/bin/lutris"),
        );
        Arc::new(LutrisDetector::new(Box::new(env), Box::new(runner)))
    }

    fn dispatcher(detector: Arc<LutrisDetector>) -> Dispatcher {
        let mut d = Dispatcher::new();
        d.register(Box::new(LutrisStatus::new(detector))).unwrap();
        d
    }

    fn frame(op: &str, payload: Value) -> String {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        serde_json::to_string(&Request {
            version: PROTOCOL_VERSION,
            op: op.to_owned(),
            request_id: "lutris-1".into(),
            sequence: 1,
            timestamp: now,
            payload,
        })
        .unwrap()
    }

    #[test]
    fn disponible_par_protocole() {
        let runner = FakeRunner::new().respond(
            "pacman -Qo",
            0,
            "/usr/bin/lutris is owned by lutris 0.5.14-1\n",
        );
        let d = dispatcher(detector_with(runner));
        let mut s = Session::new(AccessLevel::User);
        let r = d.handle_frame(
            &frame(registry::OP_LUTRIS_STATUS, Value::Null),
            &mut s,
            now(),
        );
        assert_eq!(r.code, registry::C_OK);
        let data = r.data.as_object().unwrap();
        assert_eq!(data[registry::F_LUTRIS_STATE], "Available");
        assert_eq!(data[registry::F_PACKAGE_NAME], "lutris");
        assert_eq!(data[registry::F_PACKAGE_MANAGER], "pacman");
        assert_eq!(data[registry::F_UPSTREAM_VERSION], "0.5.14");
        assert_eq!(data[registry::F_DISTRIBUTION], "arch");
    }

    #[test]
    fn refus_par_protocole_sans_erreur_de_transport() {
        // Un état de refus est une réponse OK : le client lit `F_LUTRIS_STATE`.
        let runner = FakeRunner::new().respond(
            "pacman -Qo",
            0,
            "/usr/bin/lutris is owned by lutris-git 0.5.17-1\n",
        );
        let d = dispatcher(detector_with(runner));
        let mut s = Session::new(AccessLevel::User);
        let r = d.handle_frame(
            &frame(registry::OP_LUTRIS_STATUS, Value::Null),
            &mut s,
            now(),
        );
        assert_eq!(r.code, registry::C_OK);
        assert_eq!(r.data[registry::F_LUTRIS_STATE], "UnsupportedPackage");
        assert_eq!(r.data[registry::F_PACKAGE_NAME], "lutris-git");
    }

    #[test]
    fn parametres_refuses_et_niveau_respecte() {
        let d = dispatcher(detector_with(FakeRunner::new()));
        let mut user = Session::new(AccessLevel::User);
        let r = d.handle_frame(
            &frame(registry::OP_LUTRIS_STATUS, json!({ "NOTANID1": 1 })),
            &mut user,
            now(),
        );
        assert_eq!(r.code, registry::C_BAD_REQUEST);

        let mut public = Session::new(AccessLevel::Public);
        let r = d.handle_frame(
            &frame(registry::OP_LUTRIS_STATUS, Value::Null),
            &mut public,
            now(),
        );
        assert_eq!(r.code, registry::C_UNAUTHORIZED);
    }

    #[test]
    fn rapport_sans_champ_inutile() {
        let report = DetectionReport {
            state: LutrisState::NotInstalled,
            distribution_id: None,
            binary_path: None,
        };
        let m = report_json(&report);
        assert_eq!(m.len(), 1);
        assert_eq!(m[registry::F_LUTRIS_STATE], "NotInstalled");
    }

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }
}

/// Backend Lutris de GameManager. Adaptateur fin : toute décision passe par `LutrisDetector`.
///
/// `verify` lit l'état réel dans `pga.db`. `launch` utilise uniquement `lutris:rungameid/<id>`.
/// La préparation et la désinstallation renvoient `NotImplemented` : Lutris installe et désinstalle
/// lui-même, Z-OS_API n'écrit jamais dans sa base.
pub struct LutrisGameBackend {
    detector: Arc<LutrisDetector>,
}

impl LutrisGameBackend {
    pub fn new(detector: Arc<LutrisDetector>) -> Self {
        Self { detector }
    }

    /// Accepte seulement l'état `Available` du détecteur. Tout autre état devient une erreur explicite.
    fn gate(&self) -> Result<(), BackendError> {
        let report = self.detector.detect();
        match report.state {
            LutrisState::Available(_) => Ok(()),
            other => Err(BackendError::Unavailable(format!(
                "Lutris non disponible : {}",
                other.name()
            ))),
        }
    }

    /// Identifiant `games.id` porté par `backend_ref`. Toute autre forme est refusée.
    fn lutris_id(&self, game: &Game) -> Result<i64, BackendError> {
        parse_game_ref(game.backend_ref.as_deref().unwrap_or("")).ok_or_else(|| {
            BackendError::Refused("référence Lutris invalide : identifiant games.id attendu".into())
        })
    }

    fn discover_games(&self) -> Result<Vec<LutrisGame>, BackendError> {
        let paths = self.detector.paths().ok_or_else(|| {
            BackendError::Unavailable("répertoire de données Lutris indéterminable".into())
        })?;
        discover(&paths.db_path).map_err(|e| BackendError::Unavailable(e.to_string()))
    }
}

impl GameBackend for LutrisGameBackend {
    fn name(&self) -> &'static str {
        "lutris"
    }

    fn available(&self) -> bool {
        self.gate().is_ok()
    }

    fn location(&self, _game: &Game) -> Option<PathBuf> {
        // Lutris décide de l'emplacement : il n'est pas connu de Z-OS_API.
        None
    }

    fn prepare(&self, _game: &Game) -> Result<(), BackendError> {
        self.gate()?;
        Err(BackendError::NotImplemented(
            "préparation via Lutris (à valider sur installation réelle)",
        ))
    }

    /// Vrai si la ligne existe dans `pga.db`, est installée et possède un `configpath`.
    /// Lecture seule : la base n'est jamais modifiée.
    fn verify(&self, game: &Game) -> Result<bool, BackendError> {
        self.gate()?;
        let id = self.lutris_id(game)?;
        let games = self.discover_games()?;
        Ok(games.iter().any(|g| g.id == id && g.installed))
    }

    /// Lance un jeu installé avec `lutris:rungameid/<id>`, sans shell et avec un environnement
    /// limité. L'identifiant et l'installation sont revérifiés juste avant le lancement.
    fn launch(&self, game: &Game) -> Result<Box<dyn LaunchedProcess>, BackendError> {
        self.gate()?;
        let id = self.lutris_id(game)?;
        let games = self.discover_games()?;
        match games.iter().find(|g| g.id == id) {
            Some(g) if g.installed => {}
            Some(_) => return Err(BackendError::Refused("jeu non installé dans Lutris".into())),
            None => {
                return Err(BackendError::Refused(format!(
                    "jeu {id} absent de la bibliothèque Lutris"
                )))
            }
        }
        let binary = match self.detector.detect().state {
            LutrisState::Available(install) => install.binary,
            other => {
                return Err(BackendError::Unavailable(format!(
                    "Lutris non disponible : {}",
                    other.name()
                )))
            }
        };
        self.detector
            .check_binary(&binary)
            .map_err(BackendError::Refused)?;

        // Une instance Lutris déjà lancée est une application Gtk à instance unique : elle reçoit
        // notre commande par le bus de session, la transmet, et notre processus se termine aussitôt.
        // Le jeu serait alors hors de notre arborescence, donc non supervisable. Refus explicite
        // plutôt qu'un lancement ambigu.
        let table = ProcTable::system();
        let me = std::process::id();
        let uid = table.uid_of(me).ok_or_else(|| {
            BackendError::Unavailable("propriétaire du processus courant indéterminable".into())
        })?;
        let mut foreign = table.instances(&binary, uid, &[me]);
        foreign.sort_unstable();
        if let Some(pid) = foreign.first() {
            return Err(BackendError::Refused(format!(
                "une instance Lutris tourne déjà (pid {pid}) : lancement refusé, le jeu ne serait \
                 pas supervisable"
            )));
        }

        let mut command = std::process::Command::new(&binary);
        command.arg(run_game_uri(id)).env_clear();
        for (name, value) in child_environment(|n| std::env::var(n).ok()) {
            command.env(name, value);
        }
        // Suivi par ancre `LUTRIS_GAME_UUID`, dans son propre groupe de processus.
        let process =
            LutrisProcess::spawn(command, table, std::env::temp_dir()).map_err(BackendError::Io)?;
        Ok(Box::new(process))
    }

    fn uninstall(&self, _game: &Game) -> Result<(), BackendError> {
        self.gate()?;
        Err(BackendError::NotImplemented(
            "désinstallation via Lutris (à valider sur installation réelle)",
        ))
    }
}

#[cfg(test)]
mod backend_tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use zos_games::GameState;
    use zos_lutris::fakes::{FakeEnv, FakeRunner};

    fn game() -> Game {
        Game {
            id: "g".into(),
            title: "G".into(),
            backend: "lutris".into(),
            backend_ref: None,
            state: GameState::Registered,
            last_error: None,
            revision: 0,
            stats: Default::default(),
        }
    }

    fn detector(exe: &Path, runner: FakeRunner) -> Arc<LutrisDetector> {
        let mut env = FakeEnv {
            path_dirs: vec![exe.parent().unwrap().to_path_buf()],
            os_release: Some("ID=arch\n".into()),
            ..FakeEnv::default()
        };
        env.executables.insert(exe.to_path_buf(), exe.to_path_buf());
        Arc::new(LutrisDetector::new(Box::new(env), Box::new(runner)))
    }

    fn fake_exe(name: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        dir.push(format!("zos-backend-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("lutris");
        fs::write(&exe, b"#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        exe
    }

    #[test]
    fn fichier_sans_paquet_refuse_par_le_backend() {
        // Même verdict que le détecteur : un exécutable sans paquet n'est pas disponible.
        let exe = fake_exe("unowned");
        let backend = LutrisGameBackend::new(detector(&exe, FakeRunner::new()));
        assert!(!backend.available());
        assert!(matches!(
            backend.prepare(&game()),
            Err(BackendError::Unavailable(_))
        ));
        let _ = fs::remove_dir_all(exe.parent().unwrap());
    }

    #[test]
    fn paquet_officiel_disponible_mais_operations_non_validees() {
        let exe = fake_exe("official");
        let runner = FakeRunner::new().respond(
            "pacman -Qo",
            0,
            "/usr/bin/lutris is owned by lutris 0.5.14-1\n",
        );
        let backend = LutrisGameBackend::new(detector(&exe, runner));
        // Le fichier est sous /tmp : le détecteur ne le considère pas comme /usr/bin, mais il a un propriétaire.
        assert!(backend.available());
        assert!(matches!(
            backend.prepare(&game()),
            Err(BackendError::NotImplemented(_))
        ));
        // `verify` exige d'abord une référence valide : sans référence, il refuse la lecture.
        assert!(matches!(
            backend.verify(&game()),
            Err(BackendError::Refused(_))
        ));
        // Avec une référence valide, l'emplacement Lutris est indéterminable (aucun HOME dans cet
        // environnement de test) : erreur explicite, jamais une valeur inventée.
        let mut referenced = game();
        referenced.backend_ref = Some("42".into());
        assert!(matches!(
            backend.verify(&referenced),
            Err(BackendError::Unavailable(_))
        ));
        assert!(matches!(
            backend.uninstall(&game()),
            Err(BackendError::NotImplemented(_))
        ));
        assert!(backend.location(&game()).is_none());
        let _ = fs::remove_dir_all(exe.parent().unwrap());
    }

    #[test]
    fn le_backend_ne_contredit_jamais_le_detecteur() {
        // Une seule source de vérité : pour le même environnement, backend et détecteur concordent.
        let exe = fake_exe("consistency");
        let det = detector(&exe, FakeRunner::new());
        let disponible_detecteur = matches!(det.detect().state, LutrisState::Available(_));
        let backend = LutrisGameBackend::new(det);
        assert_eq!(backend.available(), disponible_detecteur);
        let _ = fs::remove_dir_all(exe.parent().unwrap());
    }
}

#[cfg(test)]
mod games_tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use rusqlite::Connection;
    use zos_acs::{Request, PROTOCOL_VERSION};
    use zos_dispatch::{Dispatcher, Session};
    use zos_lutris::fakes::{FakeEnv, FakeRunner};

    /// Répertoire isolé par test : aucune donnée utilisateur n'est lue ni modifiée.
    fn fixture(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("zos-lutris-acs-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).unwrap();
        p
    }

    /// Base synthétique avec le sous-ensemble du schéma Lutris 0.5.14 utilisé par la découverte.
    fn write_db(path: &Path, rows: &str) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE games (
                id INTEGER PRIMARY KEY,
                name TEXT, slug TEXT, runner TEXT, platform TEXT, directory TEXT,
                installed INTEGER, configpath TEXT
            );",
        )
        .unwrap();
        conn.execute_batch(rows).unwrap();
    }

    fn detector(dir: &Path, runner: FakeRunner) -> Arc<LutrisDetector> {
        let mut env = FakeEnv {
            path_dirs: vec![PathBuf::from("/usr/bin")],
            os_release: Some("ID=arch\n".into()),
            ..FakeEnv::default()
        };
        env.executables.insert(
            PathBuf::from("/usr/bin/lutris"),
            PathBuf::from("/usr/bin/lutris"),
        );
        // Le dossier doit exister : Lutris 0.5.23 ne lit `~/.config/lutris` que dans ce cas.
        env = env
            .with_var("HOME", "/home/u")
            .with_dir("/home/u/.config/lutris")
            .with_file(
                "/home/u/.config/lutris/lutris.conf",
                &format!("[lutris]\npga_path = {}\n", dir.join("pga.db").display()),
            );
        Arc::new(LutrisDetector::new(Box::new(env), Box::new(runner)))
    }

    fn available_runner() -> FakeRunner {
        FakeRunner::new().respond(
            "pacman -Qo",
            0,
            "/usr/bin/lutris is owned by lutris 0.5.14-1\n",
        )
    }

    fn request(payload: Value) -> String {
        serde_json::to_string(&Request {
            version: PROTOCOL_VERSION,
            op: registry::OP_LUTRIS_GAMES.to_owned(),
            request_id: "lutris-games-1".into(),
            sequence: 1,
            timestamp: now(),
            payload,
        })
        .unwrap()
    }

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    fn run(dispatcher: &Dispatcher) -> zos_acs::Response {
        let mut session = Session::new(AccessLevel::User);
        dispatcher.handle_frame(&request(Value::Null), &mut session, now())
    }

    #[test]
    fn liste_les_jeux_sans_ouvrir_lutris() {
        let dir = fixture("liste");
        write_db(
            &dir.join("pga.db"),
            "INSERT INTO games (id, name, slug, runner, platform, installed, configpath, directory) VALUES
                (1, 'Celeste', 'celeste', 'wine', 'Windows', 1, 'celeste-1700000000', '/games/celeste'),
                (2, 'Celeste', 'celeste', 'wine', 'Windows', 1, NULL, '/games/celeste-2'),
                (3, 'Hollow Knight', 'hollow-knight', 'linux', 'Linux', 0, NULL, NULL);",
        );
        let mut d = Dispatcher::new();
        d.register(Box::new(LutrisGames::new(detector(
            &dir,
            available_runner(),
        ))))
        .unwrap();
        let r = run(&d);
        assert_eq!(r.code, registry::C_OK, "{:?}", r.error);
        let games = r.data[registry::F_GAMES].as_array().unwrap();
        assert_eq!(games.len(), 3);
        assert_eq!(games[0][registry::F_LUTRIS_ID], 1);
        assert_eq!(games[0][registry::F_TITLE], "Celeste");
        assert_eq!(games[0][registry::F_BACKEND], "lutris");
        assert_eq!(games[0][registry::F_BACKEND_REF], "celeste");
        assert_eq!(games[0][registry::F_RUNNER], "wine");
        assert_eq!(games[0][registry::F_CONFIG_PATH], "celeste-1700000000");
        assert_eq!(games[0][registry::F_LOCATION], "/games/celeste");
        assert_eq!(games[0][registry::F_INSTALLED], true);
        // Même slug, identifiants distincts, aucune fusion.
        assert_eq!(games[1][registry::F_LUTRIS_ID], 2);
        assert_eq!(games[1][registry::F_INSTALLED], false);
        assert_eq!(games[2][registry::F_LUTRIS_ID], 3);
        assert!(games[2].get(registry::F_CONFIG_PATH).is_none());
        assert!(games[2].get(registry::F_LOCATION).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn base_absente_donne_une_erreur_explicite() {
        let dir = fixture("absente");
        let mut d = Dispatcher::new();
        d.register(Box::new(LutrisGames::new(detector(
            &dir,
            available_runner(),
        ))))
        .unwrap();
        let r = run(&d);
        assert_eq!(r.code, registry::C_BACKEND_ERROR);
        let msg = r.error.unwrap();
        assert!(msg.contains("DatabaseMissing"), "{msg}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lutris_non_disponible_refuse_la_lecture() {
        let dir = fixture("refus");
        write_db(
            &dir.join("pga.db"),
            "INSERT INTO games (id, name, installed, configpath) VALUES (1, 'X', 1, 'x-1');",
        );
        let mut d = Dispatcher::new();
        // Aucune réponse programmée : pacman est absent, le détecteur refuse l'installation.
        d.register(Box::new(LutrisGames::new(detector(
            &dir,
            FakeRunner::new(),
        ))))
        .unwrap();
        let r = run(&d);
        assert_eq!(r.code, registry::C_BACKEND_ERROR);
        assert!(r.error.unwrap().contains("UnsupportedInstallType"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn schema_inconnu_signale_sans_reecriture() {
        let dir = fixture("schema");
        let db = dir.join("pga.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch("CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT);")
            .unwrap();
        drop(conn);
        let before = fs::read(&db).unwrap();
        let mut d = Dispatcher::new();
        d.register(Box::new(LutrisGames::new(detector(
            &dir,
            available_runner(),
        ))))
        .unwrap();
        let r = run(&d);
        assert_eq!(r.code, registry::C_BACKEND_ERROR);
        assert!(r.error.unwrap().contains("SchemaUnknown"));
        assert_eq!(fs::read(&db).unwrap(), before);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn niveau_public_refuse() {
        let dir = fixture("niveau");
        let mut d = Dispatcher::new();
        d.register(Box::new(LutrisGames::new(detector(
            &dir,
            available_runner(),
        ))))
        .unwrap();
        let mut public = Session::new(AccessLevel::Public);
        let r = d.handle_frame(&request(Value::Null), &mut public, now());
        assert_eq!(r.code, registry::C_UNAUTHORIZED);
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Lancement Lutris avec un exécutable factice : aucun Lutris réel, aucune donnée utilisateur.
#[cfg(test)]
mod launch_tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use rusqlite::Connection;
    use zos_games::{GameState, LaunchedProcess};
    use zos_lutris::fakes::{FakeEnv, FakeRunner};

    struct Fixture {
        dir: PathBuf,
        args_file: PathBuf,
        env_file: PathBuf,
        backend: LutrisGameBackend,
    }

    fn setup(name: &str, installed: bool) -> Fixture {
        let mut dir = std::env::temp_dir();
        dir.push(format!("zos-lutris-launch-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();

        let db = dir.join("pga.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT, slug TEXT, runner TEXT,
                installed INTEGER, configpath TEXT);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO games (id, name, slug, runner, installed, configpath)
             VALUES (42, 'Celeste', 'celeste', 'wine', ?1, 'celeste-1')",
            [if installed { 1 } else { 0 }],
        )
        .unwrap();
        drop(conn);

        let exe = dir.join("lutris");
        let args_file = dir.join("args.txt");
        let env_file = dir.join("env.txt");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\nenv > '{}'\nexec sleep 5\n",
            args_file.display(),
            env_file.display()
        );
        fs::write(&exe, script).unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();

        let mut env = FakeEnv {
            path_dirs: vec![dir.clone()],
            os_release: Some("ID=arch\n".into()),
            ..FakeEnv::default()
        };
        env.executables.insert(exe.clone(), exe.clone());
        // Le dossier doit exister : Lutris 0.5.23 ne lit `~/.config/lutris` que dans ce cas.
        env = env
            .with_var("HOME", "/home/u")
            .with_dir("/home/u/.config/lutris")
            .with_file(
                "/home/u/.config/lutris/lutris.conf",
                &format!("[lutris]\npga_path = {}\n", db.display()),
            );
        let runner = FakeRunner::new().respond(
            "pacman -Qo",
            0,
            &format!("{} is owned by lutris 0.5.14-1\n", exe.display()),
        );
        let detector = Arc::new(LutrisDetector::new(Box::new(env), Box::new(runner)));
        Fixture {
            dir,
            args_file,
            env_file,
            backend: LutrisGameBackend::new(detector),
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn game(reference: Option<&str>) -> Game {
        Game {
            id: "celeste".into(),
            title: "Celeste".into(),
            backend: "lutris".into(),
            backend_ref: reference.map(str::to_owned),
            state: GameState::Installed,
            last_error: None,
            revision: 0,
            stats: Default::default(),
        }
    }

    fn wait_for(path: &Path) -> String {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Ok(text) = fs::read_to_string(path) {
                if !text.is_empty() {
                    return text;
                }
            }
            assert!(Instant::now() < deadline, "fichier non écrit : {path:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait_exit(process: &mut dyn LaunchedProcess) -> zos_games::ProcessExit {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(exit) = process.try_wait().unwrap() {
                return exit;
            }
            assert!(Instant::now() < deadline, "processus toujours actif");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn verification_lit_l_etat_reel_de_la_base() {
        let f = setup("verify", true);
        assert!(f.backend.verify(&game(Some("42"))).unwrap());
        assert!(!f.backend.verify(&game(Some("1"))).unwrap());
        assert!(f.backend.verify(&game(Some("abc"))).is_err());
    }

    #[test]
    fn lance_avec_rungameid_et_supervise_le_processus() {
        let f = setup("lance", true);
        let mut process = f.backend.launch(&game(Some("42"))).unwrap();
        assert!(process.pid() > 0);
        let args = wait_for(&f.args_file);
        assert_eq!(args, "lutris:rungameid/42\n");
        assert!(
            !args.contains("lutris:celeste"),
            "la forme par slug est interdite"
        );
        let env = wait_for(&f.env_file);
        assert!(env.contains("PATH=/usr/sbin:/usr/bin:/sbin:/bin"));

        // Arrêt propre du processus lancé.
        process.terminate().unwrap();
        let exit = wait_exit(process.as_mut());
        assert!(exit.code.is_none() || exit.code == Some(128), "{exit:?}");
    }

    #[test]
    fn reference_invalide_refusee_sans_lancement() {
        let f = setup("refus-ref", true);
        for raw in [
            None,
            Some(""),
            Some("0"),
            Some("-1"),
            Some("1;id"),
            Some("../1"),
        ] {
            let e = match f.backend.launch(&game(raw)) {
                Ok(p) => panic!("lancement accepté pour {raw:?} : pid {}", p.pid()),
                Err(e) => e,
            };
            assert!(matches!(e, BackendError::Refused(_)), "{raw:?} : {e:?}");
        }
        assert!(!f.args_file.exists(), "aucun processus n'a été lancé");
    }

    #[test]
    fn jeu_non_installe_refuse() {
        let f = setup("refus-installe", false);
        let e = match f.backend.launch(&game(Some("42"))) {
            Ok(p) => panic!("lancement accepté : pid {}", p.pid()),
            Err(e) => e,
        };
        assert!(matches!(e, BackendError::Refused(_)), "{e:?}");
        assert!(!f.args_file.exists());
    }

    /// Application Gtk à instance unique : si une instance tourne, la commande serait transmise et
    /// le processus lancé mourrait aussitôt. Le lancement doit être refusé, pas tenté.
    #[test]
    fn instance_lutris_deja_lancee_refusee() {
        let f = setup("instance-occupee", true);
        let exe = f.dir.join("lutris");
        // Instance longue : le processus garde le chemin du binaire dans sa ligne de commande.
        fs::write(&exe, b"#!/bin/sh\nsleep 5\n").unwrap();
        let mut instance = std::process::Command::new(&exe)
            .env_clear()
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        // Attendre que l'instance soit visible dans /proc.
        let uid = zos_lutris::ProcTable::system()
            .uid_of(std::process::id())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline
            && zos_lutris::ProcTable::system()
                .instances(&exe, uid, &[])
                .is_empty()
        {
            std::thread::sleep(Duration::from_millis(10));
        }

        let e = match f.backend.launch(&game(Some("42"))) {
            Ok(p) => panic!("lancement accepté malgré une instance : pid {}", p.pid()),
            Err(e) => e,
        };
        assert!(matches!(e, BackendError::Refused(_)), "{e:?}");
        assert!(e.to_string().contains("instance"), "{e}");

        let _ = instance.kill();
        let _ = instance.wait();
    }

    #[test]
    fn base_absente_signalee() {
        let f = setup("base-absente", true);
        fs::remove_file(f.dir.join("pga.db")).unwrap();
        let e = match f.backend.launch(&game(Some("42"))) {
            Ok(p) => panic!("lancement accepté : pid {}", p.pid()),
            Err(e) => e,
        };
        assert!(matches!(e, BackendError::Unavailable(_)), "{e:?}");
    }
}
