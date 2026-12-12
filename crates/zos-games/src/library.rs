//! Registre de jeux de Z-G OS : fichier JSON, validation stricte, migration de version, écriture
//! atomique et durable (0600).
//!
//! Ce fichier est le **registre des jeux**. Il ne faut pas le confondre avec le **registre des
//! opérations ACS** (`acs/registry.tsv`), qui décrit le protocole réseau. Pour qu'aucun des deux ne
//! soit pris pour l'autre, le fichier écrit depuis la v3 porte le marqueur `"kind": "z-games-library"`.
//!
//! ## Versions du format
//!
//! | Version | Apport |
//! |---|---|
//! | 1 | `id`, `title`, `backend`, `backend_ref`, `state`, `last_error` |
//! | 2 | ajout de `revision` |
//! | 3 | ajout de `stats` (temps de jeu, sessions, dernière session), marqueur `kind` |
//!
//! Un fichier v1 ou v2 est lu, migré en mémoire, puis réécrit en v3 à la première écriture réussie.
//! Une version inconnue ou un contenu invalide est refusé et le fichier n'est jamais réécrit.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::Game;

/// Version écrite par cette version du logiciel.
pub const FILE_VERSION: u32 = 3;
/// Versions lisibles (la v1 et la v2 sont migrées à la lecture).
const READABLE_VERSIONS: &[u32] = &[1, 2, 3];
/// Marqueur de fichier, écrit depuis la v3. Il distingue ce fichier du registre des opérations ACS.
pub const LIBRARY_KIND: &str = "z-games-library";

#[derive(Debug)]
pub enum LibraryError {
    Io(io::Error),
    Format(String),
}

impl std::fmt::Display for LibraryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LibraryError::Io(e) => write!(f, "bibliothèque : {e}"),
            LibraryError::Format(m) => write!(f, "bibliothèque illisible : {m}"),
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<io::Error> for LibraryError {
    fn from(e: io::Error) -> Self {
        LibraryError::Io(e)
    }
}

#[derive(Serialize, Deserialize)]
struct FileDto {
    /// Absent en v1 et v2. Contrôlé s'il est présent : il doit désigner un registre de jeux.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    version: u32,
    games: Vec<Game>,
}

#[derive(Debug, Clone)]
pub struct Library {
    games: BTreeMap<String, Game>,
    /// Version du fichier dont cette bibliothèque vient (ou `FILE_VERSION` si elle est neuve).
    source_version: u32,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            games: BTreeMap::new(),
            source_version: FILE_VERSION,
        }
    }
}

impl Library {
    /// Lit le contenu JSON (v1, v2 ou v3).
    ///
    /// Étapes : marqueur de fichier, version, migration, puis validation stricte de chaque jeu.
    /// Toute autre version ou tout contenu invalide est refusé.
    pub fn from_json(text: &str) -> Result<Self, LibraryError> {
        let dto: FileDto =
            serde_json::from_str(text).map_err(|e| LibraryError::Format(e.to_string()))?;
        if let Some(kind) = &dto.kind {
            if kind != LIBRARY_KIND {
                return Err(LibraryError::Format(format!(
                    "ce fichier n'est pas un registre de jeux Z-G OS (marqueur « {kind} »)"
                )));
            }
        }
        if !READABLE_VERSIONS.contains(&dto.version) {
            return Err(LibraryError::Format(format!(
                "version {} inconnue",
                dto.version
            )));
        }
        let source_version = dto.version;
        let dto = migrate(dto);
        let mut games = BTreeMap::new();
        for g in dto.games {
            g.validate()
                .map_err(|m| LibraryError::Format(format!("v{source_version} : {m}")))?;
            if games.insert(g.id.clone(), g).is_some() {
                return Err(LibraryError::Format("identifiant de jeu dupliqué".into()));
            }
        }
        Ok(Self {
            games,
            source_version,
        })
    }

    /// Sérialise au format courant (v3) après validation de tous les jeux.
    pub fn to_json(&self) -> Result<String, LibraryError> {
        for g in self.games.values() {
            g.validate()
                .map_err(|m| LibraryError::Format(format!("écriture refusée : {m}")))?;
        }
        let dto = FileDto {
            kind: Some(LIBRARY_KIND.to_owned()),
            version: FILE_VERSION,
            games: self.games.values().cloned().collect(),
        };
        serde_json::to_string_pretty(&dto).map_err(|e| LibraryError::Format(e.to_string()))
    }

    /// Charge la bibliothèque. Un fichier absent donne une bibliothèque vide. Ne réécrit jamais le fichier.
    pub fn load(path: &Path) -> Result<Self, LibraryError> {
        match fs::read_to_string(path) {
            Ok(text) => Self::from_json(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Écriture atomique et durable.
    pub fn save(&self, path: &Path) -> Result<(), LibraryError> {
        let json = self.to_json()?;
        write_atomic(path, json.as_bytes())
    }

    /// Version du fichier d'origine. Vaut `FILE_VERSION` pour une bibliothèque neuve.
    pub fn source_version(&self) -> u32 {
        self.source_version
    }

    /// Vrai si le fichier d'origine est plus ancien que le format courant : une réécriture le migre.
    pub fn needs_upgrade(&self) -> bool {
        self.source_version < FILE_VERSION
    }

    /// Marque la bibliothèque comme conforme au format courant (après une écriture réussie).
    pub fn mark_current(&mut self) {
        self.source_version = FILE_VERSION;
    }

    pub fn contains(&self, id: &str) -> bool {
        self.games.contains_key(id)
    }

    pub fn get(&self, id: &str) -> Option<&Game> {
        self.games.get(id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Game> {
        self.games.get_mut(id)
    }

    /// Ajoute un jeu. Renvoie `false` si l'identifiant existe déjà.
    pub fn insert(&mut self, game: Game) -> bool {
        if self.games.contains_key(&game.id) {
            return false;
        }
        self.games.insert(game.id.clone(), game);
        true
    }

    /// Remplace ou insère un jeu, sans contrôle de doublon (l'appelant a déjà vérifié).
    pub fn put(&mut self, game: Game) {
        self.games.insert(game.id.clone(), game);
    }

    pub fn remove(&mut self, id: &str) -> Option<Game> {
        self.games.remove(id)
    }

    /// Jeux triés par identifiant.
    pub fn list(&self) -> Vec<&Game> {
        self.games.values().collect()
    }
}

/// Migration de fichier, version par version.
///
/// Les champs ajoutés par la v2 (`revision`) et par la v3 (`stats`, marqueur `kind`) ont une valeur par
/// défaut déclarée dans le type : la migration les matérialise sans toucher aux autres champs.
/// Aucun identifiant, aucune référence de backend et aucun état ne sont modifiés.
fn migrate(mut dto: FileDto) -> FileDto {
    dto.version = FILE_VERSION;
    dto.kind = Some(LIBRARY_KIND.to_owned());
    dto
}

/// Abstraction interne du stockage de la bibliothèque. Ce n'est PAS une boutique : c'est le point
/// d'écriture du fichier JSON, remplaçable par une version simulée pour tester les pannes d'écriture.
pub trait LibraryStorage: Send + Sync {
    fn load(&self) -> Result<Library, LibraryError>;
    fn save(&self, library: &Library) -> Result<(), LibraryError>;
}

/// Stockage réel : fichier JSON à chemin fixe.
pub struct JsonStorage {
    path: PathBuf,
}

impl JsonStorage {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl LibraryStorage for JsonStorage {
    fn load(&self) -> Result<Library, LibraryError> {
        Library::load(&self.path)
    }

    fn save(&self, library: &Library) -> Result<(), LibraryError> {
        library.save(&self.path)
    }
}

/// Écrit `bytes` dans `path` de façon atomique : fichier temporaire 0600 synchronisé, renommage,
/// puis synchronisation du répertoire pour rendre le renommage durable.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), LibraryError> {
    let name = path
        .file_name()
        .ok_or_else(|| LibraryError::Format("chemin invalide".into()))?;
    let dir = path
        .parent()
        .ok_or_else(|| LibraryError::Format("chemin sans répertoire".into()))?;
    let tmp = dir.join(format!(".{}.tmp", name.to_string_lossy()));
    let _ = fs::remove_file(&tmp);
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    fs::rename(&tmp, path)?;
    File::open(dir)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{GameState, GameStats};

    fn game(id: &str) -> Game {
        Game {
            id: id.into(),
            title: "Titre".into(),
            backend: "native".into(),
            backend_ref: None,
            state: GameState::Registered,
            last_error: None,
            revision: 0,
            stats: GameStats::default(),
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("zos-library-{}-{}", std::process::id(), name));
        let _ = fs::remove_file(&p);
        p
    }

    #[test]
    fn sauvegarde_et_relecture_en_v3() {
        let path = tmp("roundtrip.json");
        let mut lib = Library::default();
        assert!(lib.insert(game("alpha")));
        lib.save(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"version\": 3"));
        assert!(text.contains("\"kind\": \"z-games-library\""));
        let back = Library::load(&path).unwrap();
        assert!(back.contains("alpha"));
        assert_eq!(back.source_version(), FILE_VERSION);
        assert!(!back.needs_upgrade());
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn fichier_absent_donne_une_bibliotheque_vide() {
        let lib = Library::load(&tmp("absent.json")).unwrap();
        assert!(lib.list().is_empty());
        assert!(!lib.needs_upgrade());
    }

    #[test]
    fn lit_la_v1_et_migre_la_revision() {
        let v1 = r#"{"version":1,"games":[{"id":"doom","title":"Doom","backend":"native",
            "backend_ref":null,"state":"installed","last_error":null}]}"#;
        let lib = Library::from_json(v1).unwrap();
        let g = lib.get("doom").unwrap();
        assert_eq!(g.state, GameState::Installed);
        assert_eq!(g.revision, 0);
        assert_eq!(g.stats, GameStats::default());
        assert_eq!(lib.source_version(), 1);
        assert!(lib.needs_upgrade());
    }

    const V2_FILE: &str = r#"{"version":2,"games":[
      {"id":"ori","title":"Ori","backend":"lutris","backend_ref":"ori-and-the-blind-forest",
       "state":"installed","last_error":null,"revision":4}]}"#;

    #[test]
    fn lit_la_v2_conserve_identifiants_et_references() {
        let lib = Library::from_json(V2_FILE).unwrap();
        let g = lib.get("ori").unwrap();
        assert_eq!(g.id, "ori");
        assert_eq!(g.backend, "lutris");
        assert_eq!(g.backend_ref.as_deref(), Some("ori-and-the-blind-forest"));
        assert_eq!(g.revision, 4);
        assert_eq!(g.stats, GameStats::default());
        assert!(lib.needs_upgrade());
    }

    #[test]
    fn la_migration_reecrit_le_fichier_en_v3() {
        let path = tmp("migrate.json");
        fs::write(&path, V2_FILE).unwrap();
        let mut lib = Library::load(&path).unwrap();
        lib.mark_current();
        lib.save(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"version\": 3"));
        assert!(text.contains("\"kind\""));
        let back = Library::from_json(&text).unwrap();
        assert_eq!(
            back.get("ori").unwrap().backend_ref.as_deref(),
            Some("ori-and-the-blind-forest")
        );
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn statistiques_durables_conservees() {
        let mut lib = Library::default();
        let mut g = game("celeste");
        g.stats.record_launch(1_000);
        g.stats.record_session(120, 1_120, Some(0));
        lib.put(g);
        let text = lib.to_json().unwrap();
        let back = Library::from_json(&text).unwrap();
        let s = &back.get("celeste").unwrap().stats;
        assert_eq!(s.playtime_secs, 120);
        assert_eq!(s.sessions, 1);
        assert_eq!(s.last_launch_at, Some(1_000));
        assert_eq!(s.last_end_at, Some(1_120));
        assert_eq!(s.last_exit_code, Some(0));
    }

    #[test]
    fn refuse_version_inconnue_et_corruption() {
        assert!(matches!(
            Library::from_json(r#"{"version":4,"games":[]}"#),
            Err(LibraryError::Format(_))
        ));
        assert!(matches!(
            Library::from_json("{pas du json"),
            Err(LibraryError::Format(_))
        ));
    }

    #[test]
    fn refuse_un_fichier_du_registre_acs() {
        let text = r#"{"kind":"acs-registry","version":8,"games":[]}"#;
        let e = Library::from_json(text).unwrap_err().to_string();
        assert!(e.contains("acs-registry"), "{e}");
        // Un fichier v1/v2 sans marqueur reste accepté.
        assert!(Library::from_json(r#"{"version":2,"games":[]}"#).is_ok());
    }

    #[test]
    fn refuse_des_donnees_invalides_a_la_lecture() {
        let mauvais_id = r#"{"version":3,"games":[{"id":"../etc","title":"T","backend":"native","backend_ref":null,"state":"registered","last_error":null}]}"#;
        assert!(Library::from_json(mauvais_id).is_err());
        let temps_impossible = r#"{"version":3,"games":[{"id":"x","title":"T","backend":"native","backend_ref":null,"state":"registered","last_error":null,"stats":{"playtime_secs":999999999999,"sessions":1}}]}"#;
        assert!(Library::from_json(temps_impossible).is_err());
        let backend_inconnu = r#"{"version":2,"games":[{"id":"x","title":"T","backend":"Steam","backend_ref":null,"state":"registered","last_error":null,"revision":0}]}"#;
        assert!(Library::from_json(backend_inconnu).is_err());
    }

    #[test]
    fn refuse_d_ecrire_un_jeu_invalide() {
        let mut lib = Library::default();
        let mut g = game("x");
        g.title = String::new();
        lib.put(g);
        assert!(matches!(lib.to_json(), Err(LibraryError::Format(_))));
    }

    #[test]
    fn insertion_en_double_refusee() {
        let mut lib = Library::default();
        assert!(lib.insert(game("x")));
        assert!(!lib.insert(game("x")));
    }

    #[test]
    fn ecriture_ne_laisse_pas_de_fichier_temporaire() {
        let dir = tmp("tmpdir");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("library.json");
        Library::default().save(&path).unwrap();
        assert!(!dir.join(".library.json.tmp").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
