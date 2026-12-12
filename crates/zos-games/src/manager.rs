//! GameManager : orchestration de la bibliothèque et des backends.
//!
//! Protocole de chaque opération qui touche aux fichiers (trois temps) :
//! 1. **Réservation** du jeu (marqueur d'opération) et lecture d'un instantané, sous un verrou très court.
//! 2. **Intention** : l'état transitoire (`Preparing` ou `Uninstalling`) est persisté AVANT tout appel backend.
//!    Si cette écriture échoue, le backend n'est jamais appelé.
//! 3. **Appel backend SANS verrou**, puis **résultat** : l'état final est persisté, et seulement après succès
//!    publié en mémoire.
//!
//! Garanties :
//! - le verrou n'est jamais tenu pendant un appel backend ; les lectures restent immédiates ;
//! - deux opérations sur un même jeu : la seconde reçoit `Busy` ; deux jeux différents s'exécutent en parallèle ;
//! - la mémoire reflète toujours le dernier état persisté, sauf après un échec d'écriture de l'intention ;
//! - un état transitoire rencontré sans réservation (interruption, panique, arrêt) est réconcilié à partir de
//!   l'état réel observé. Aucune suppression n'est jamais faite pour « rattraper » un état incertain.
//!
//! Les effets de bord des backends ne sont pas annulés automatiquement : un retour arrière pourrait supprimer
//! des fichiers placés par l'utilisateur.
//!
//! Métadonnées durables : un lancement réussi incrémente `sessions` et date `last_launch_at` ; la première
//! observation d'une fin de session ajoute le temps de jeu et date `last_end_at`. Une session déjà comptée
//! ne l'est jamais deux fois.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::backend::{BackendError, GameBackend, Observed};
use crate::library::{JsonStorage, Library, LibraryError, LibraryStorage};
use crate::model::{valid_backend_ref, valid_game_id, valid_title, Game, GameState, GameStats};
use crate::supervisor::{RunPhase, RunRegistry, RunStatus, DEFAULT_GRACE};

/// Attente maximale de `stop` : délai de grâce de SIGTERM, plus une marge.
pub const STOP_WAIT: Duration = DEFAULT_GRACE.saturating_add(Duration::from_secs(1));

/// Message conservé quand une désinstallation a été interrompue alors que des fichiers subsistent.
pub const INTERRUPTED_UNINSTALL: &str = "désinstallation interrompue : fichiers restants conservés";

#[derive(Debug)]
pub enum GameError {
    InvalidId,
    InvalidTitle,
    /// Référence de backend vide, trop longue ou contenant un caractère de contrôle.
    InvalidRef,
    UnknownBackend(String),
    NotFound(String),
    Conflict(String),
    InvalidState {
        op: &'static str,
        state: GameState,
    },
    /// Une autre opération est en cours sur ce jeu.
    Busy(String),
    Backend(BackendError),
    Storage(LibraryError),
    /// Le backend a échoué ET la persistance de l'état d'échec a aussi échoué : les deux causes sont conservées.
    Combined {
        backend: BackendError,
        storage: LibraryError,
    },
    /// Le backend a réussi, mais l'état final n'a pas pu être persisté. Un état transitoire reste sur disque
    /// et sera réconcilié.
    StateUnsaved {
        op: &'static str,
        storage: LibraryError,
    },
}

impl std::fmt::Display for GameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GameError::InvalidId => write!(f, "identifiant de jeu invalide"),
            GameError::InvalidTitle => write!(f, "titre invalide"),
            GameError::InvalidRef => write!(f, "référence de backend invalide"),
            GameError::UnknownBackend(b) => write!(f, "backend inconnu : {b}"),
            GameError::NotFound(id) => write!(f, "jeu introuvable : {id}"),
            GameError::Conflict(id) => write!(f, "jeu déjà présent : {id}"),
            GameError::InvalidState { op, state } => {
                write!(f, "opération {op} impossible dans l'état {}", state.as_str())
            }
            GameError::Busy(id) => write!(f, "opération déjà en cours sur ce jeu : {id}"),
            GameError::Backend(e) => write!(f, "{e}"),
            GameError::Storage(e) => write!(f, "{e}"),
            GameError::Combined { backend, storage } => {
                write!(f, "{backend} ; de plus, la persistance a échoué : {storage}")
            }
            GameError::StateUnsaved { op, storage } => write!(
                f,
                "{op} effectué mais l'état n'a pas été enregistré (réconciliation au prochain accès) : {storage}"
            ),
        }
    }
}

impl std::error::Error for GameError {}

#[derive(Debug)]
struct Inner {
    library: Library,
    /// Jeux ayant une opération en cours. Ce marqueur n'est pas persisté.
    busy: BTreeSet<String>,
    /// Date de lancement de la dernière session déjà comptabilisée, par jeu. Non persisté : après un
    /// redémarrage, la session en cours n'est pas comptée, car sa durée réelle est inconnue.
    accounted: BTreeMap<String, u64>,
}

pub struct GameManager {
    inner: Mutex<Inner>,
    storage: Box<dyn LibraryStorage>,
    library_path: PathBuf,
    backends: HashMap<&'static str, Box<dyn GameBackend>>,
    /// Processus lancés. Séparé du verrou de la bibliothèque : une lecture n'attend jamais un jeu.
    runs: RunRegistry,
}

/// Réservation d'un jeu pour la durée d'une opération. Libérée à la destruction, même en cas de panique.
struct Reservation<'a> {
    manager: &'a GameManager,
    id: String,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        self.manager.lock().busy.remove(&self.id);
    }
}

impl GameManager {
    /// Ouvre (ou crée) la bibliothèque JSON à `library_path`, puis réconcilie les états transitoires.
    pub fn open(
        library_path: impl Into<PathBuf>,
        backends: Vec<Box<dyn GameBackend>>,
    ) -> Result<Self, GameError> {
        let path = library_path.into();
        Self::build(Box::new(JsonStorage::new(path.clone())), path, backends)
    }

    /// Ouvre la bibliothèque avec un stockage fourni (tests de pannes, stockage alternatif).
    pub fn with_storage(
        storage: Box<dyn LibraryStorage>,
        backends: Vec<Box<dyn GameBackend>>,
    ) -> Result<Self, GameError> {
        Self::build(storage, PathBuf::new(), backends)
    }

    fn build(
        storage: Box<dyn LibraryStorage>,
        library_path: PathBuf,
        backends: Vec<Box<dyn GameBackend>>,
    ) -> Result<Self, GameError> {
        let mut library = storage.load().map_err(GameError::Storage)?;
        // Migration de fichier : un format plus ancien est réécrit au format courant. L'écriture est
        // tentée une fois ; si elle échoue (disque en lecture seule, quota), la mémoire reste migrée et
        // la prochaine écriture réussie réécrira le fichier. Aucune donnée n'est perdue.
        if library.needs_upgrade() {
            let _ = storage.save(&library);
        }
        library.mark_current();
        let mut map = HashMap::new();
        for b in backends {
            map.insert(b.name(), b);
        }
        let manager = Self {
            inner: Mutex::new(Inner {
                library,
                busy: BTreeSet::new(),
                accounted: BTreeMap::new(),
            }),
            storage,
            library_path,
            backends: map,
            runs: RunRegistry::new(),
        };
        manager.reconcile_at_open()?;
        Ok(manager)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn backend(&self, name: &str) -> Result<&dyn GameBackend, GameError> {
        self.backends
            .get(name)
            .map(|b| b.as_ref())
            .ok_or_else(|| GameError::UnknownBackend(name.to_owned()))
    }

    /// Réserve un jeu. Une seconde réservation concurrente échoue immédiatement avec `Busy`.
    fn reserve(&self, id: &str) -> Result<Reservation<'_>, GameError> {
        let mut inner = self.lock();
        if !inner.busy.insert(id.to_owned()) {
            return Err(GameError::Busy(id.to_owned()));
        }
        Ok(Reservation {
            manager: self,
            id: id.to_owned(),
        })
    }

    fn snapshot(&self, id: &str) -> Result<Game, GameError> {
        self.lock()
            .library
            .get(id)
            .cloned()
            .ok_or_else(|| GameError::NotFound(id.to_owned()))
    }

    /// Persiste une version d'un jeu, puis la publie en mémoire. En cas d'échec, la mémoire ne change pas.
    fn persist_put(&self, game: Game) -> Result<Game, GameError> {
        let mut inner = self.lock();
        let mut next = inner.library.clone();
        next.put(game.clone());
        self.storage.save(&next).map_err(GameError::Storage)?;
        inner.library = next;
        Ok(game)
    }

    /// Réserve, lit l'instantané et réconcilie un état transitoire si nécessaire.
    fn begin(&self, id: &str) -> Result<(Reservation<'_>, Game), GameError> {
        let reservation = self.reserve(id)?;
        let snapshot = self.snapshot(id)?;
        let game = if snapshot.state.is_transient() {
            let resolved = self.resolve(&snapshot);
            self.persist_put(resolved)?
        } else {
            snapshot
        };
        Ok((reservation, game))
    }

    /// Décide de l'état réel d'un jeu resté dans un état transitoire, à partir de l'observation des fichiers.
    /// Ne modifie aucun fichier.
    fn resolve(&self, game: &Game) -> Game {
        let observed = match self.backends.get(game.backend.as_str()) {
            Some(b) => b.observe(game),
            None => Err(BackendError::Unavailable(format!(
                "backend inconnu : {}",
                game.backend
            ))),
        };
        let mut out = game.clone();
        match (game.state, observed) {
            (GameState::Preparing, Ok(Observed::Absent)) => {
                out.state = GameState::Registered;
                out.last_error = None;
            }
            (GameState::Preparing, Ok(_)) => {
                out.state = GameState::Prepared;
                out.last_error = None;
            }
            (GameState::Uninstalling, Ok(Observed::Absent)) => {
                out.state = GameState::Registered;
                out.last_error = None;
            }
            (GameState::Uninstalling, Ok(_)) => {
                out.state = GameState::Failed;
                out.last_error = Some(INTERRUPTED_UNINSTALL.into());
            }
            (_, Err(e)) => {
                out.state = GameState::Failed;
                out.last_error = Some(format!("état incertain : {e}"));
            }
            (_, Ok(_)) => {}
        }
        if out != *game {
            out.revision += 1;
        }
        out
    }

    /// Réconcilie les états transitoires au chargement. Aucune opération ne tourne encore à ce moment.
    fn reconcile_at_open(&self) -> Result<(), GameError> {
        let pending: Vec<Game> = self
            .lock()
            .library
            .list()
            .into_iter()
            .filter(|g| g.state.is_transient())
            .cloned()
            .collect();
        for game in pending {
            let resolved = self.resolve(&game);
            self.persist_put(resolved)?;
        }
        Ok(())
    }

    /// Enregistre un jeu dans la bibliothèque, à l'état `Registered`.
    pub fn add(
        &self,
        id: &str,
        title: &str,
        backend: &str,
        backend_ref: Option<&str>,
    ) -> Result<Game, GameError> {
        if !valid_game_id(id) {
            return Err(GameError::InvalidId);
        }
        if !valid_title(title) {
            return Err(GameError::InvalidTitle);
        }
        if let Some(reference) = backend_ref {
            if !valid_backend_ref(reference) {
                return Err(GameError::InvalidRef);
            }
        }
        self.backend(backend)?;
        let game = Game {
            id: id.to_owned(),
            title: title.to_owned(),
            backend: backend.to_owned(),
            backend_ref: backend_ref.map(str::to_owned),
            state: GameState::Registered,
            last_error: None,
            revision: 0,
            stats: Default::default(),
        };
        let mut inner = self.lock();
        if inner.library.contains(id) {
            return Err(GameError::Conflict(id.to_owned()));
        }
        let mut next = inner.library.clone();
        next.put(game.clone());
        self.storage.save(&next).map_err(GameError::Storage)?;
        inner.library = next;
        Ok(game)
    }

    /// Retire un jeu de la bibliothèque. Refusé si quelque chose est préparé ou installé.
    pub fn remove(&self, id: &str) -> Result<(), GameError> {
        let (_reservation, game) = self.begin(id)?;
        if !game.state.can_remove() {
            return Err(GameError::InvalidState {
                op: "remove",
                state: game.state,
            });
        }
        let mut inner = self.lock();
        let mut next = inner.library.clone();
        next.remove(id);
        self.storage.save(&next).map_err(GameError::Storage)?;
        inner.library = next;
        Ok(())
    }

    /// Informations du jeu et emplacement, s'il est connu. Ne prend le verrou que pour lire l'instantané.
    pub fn get(&self, id: &str) -> Result<(Game, Option<PathBuf>), GameError> {
        let game = self.snapshot(id)?;
        let location = self
            .backends
            .get(game.backend.as_str())
            .and_then(|b| b.location(&game));
        Ok((game, location))
    }

    pub fn list(&self) -> Vec<Game> {
        self.lock().library.list().into_iter().cloned().collect()
    }

    /// Statistiques durables d'un jeu, sans appel backend et sans attendre une opération en cours.
    pub fn stats(&self, id: &str) -> Result<GameStats, GameError> {
        self.snapshot(id).map(|g| g.stats)
    }

    /// Emplacement du jeu, s'il est géré par Z-OS_API.
    pub fn location(&self, id: &str) -> Result<Option<PathBuf>, GameError> {
        self.get(id).map(|(_, loc)| loc)
    }

    /// Transforme une erreur d'écriture de l'état final en `StateUnsaved`, les autres erreurs restent telles quelles.
    fn unsaved(op: &'static str, e: GameError) -> GameError {
        match e {
            GameError::Storage(storage) => GameError::StateUnsaved { op, storage },
            other => other,
        }
    }

    /// Persiste l'état d'échec d'une opération de backend. Renvoie l'erreur à remonter, en conservant
    /// l'erreur du backend si la persistance échoue aussi.
    fn fail_with(&self, mut game: Game, e: BackendError) -> GameError {
        game.state = GameState::Failed;
        game.last_error = Some(e.to_string());
        game.revision += 1;
        match self.persist_put(game) {
            Ok(_) => GameError::Backend(e),
            Err(GameError::Storage(storage)) => GameError::Combined {
                backend: e,
                storage,
            },
            Err(other) => other,
        }
    }

    /// Prépare l'installation : `Registered`/`Failed` -> `Prepared`.
    pub fn prepare(&self, id: &str) -> Result<Game, GameError> {
        let (_reservation, game) = self.begin(id)?;
        if !game.state.can_prepare() {
            return Err(GameError::InvalidState {
                op: "prepare",
                state: game.state,
            });
        }
        let backend = self.backend(&game.backend)?;

        let mut intent = game.clone();
        intent.state = GameState::Preparing;
        intent.last_error = None;
        intent.revision += 1;
        let intent = self.persist_put(intent)?;

        match backend.prepare(&intent) {
            Ok(()) => {
                let mut done = intent;
                done.state = GameState::Prepared;
                done.revision += 1;
                self.persist_put(done)
                    .map_err(|e| Self::unsaved("prepare", e))
            }
            Err(e) => Err(self.fail_with(intent, e)),
        }
    }

    /// Vérifie le contenu : `Prepared` -> `Installed` si présent ; `Installed` -> `Failed` s'il a disparu.
    /// Renvoie (installé, jeu).
    pub fn verify(&self, id: &str) -> Result<(bool, Game), GameError> {
        let (_reservation, game) = self.begin(id)?;
        if !game.state.can_verify() {
            return Err(GameError::InvalidState {
                op: "verify",
                state: game.state,
            });
        }
        let backend = self.backend(&game.backend)?;
        match backend.verify(&game) {
            Ok(true) => {
                let mut next = game.clone();
                next.state = GameState::Installed;
                next.last_error = None;
                if next == game {
                    return Ok((true, game));
                }
                next.revision += 1;
                Ok((true, self.persist_put(next)?))
            }
            Ok(false) => {
                let mut next = game.clone();
                if next.state == GameState::Installed {
                    next.state = GameState::Failed;
                    next.last_error = Some("contenu absent".into());
                }
                if next == game {
                    return Ok((false, game));
                }
                next.revision += 1;
                Ok((false, self.persist_put(next)?))
            }
            Err(e) => Err(self.fail_with(game, e)),
        }
    }

    /// Désinstalle : `Prepared`/`Installed`/`Failed` -> `Registered`. En cas d'échec -> `Failed`.
    ///
    /// L'intention `Uninstalling` est persistée AVANT la suppression : si elle échoue, rien n'est supprimé.
    pub fn uninstall(&self, id: &str) -> Result<Game, GameError> {
        let (_reservation, game) = self.begin(id)?;
        if !game.state.can_uninstall() {
            return Err(GameError::InvalidState {
                op: "uninstall",
                state: game.state,
            });
        }
        let backend = self.backend(&game.backend)?;

        let mut intent = game.clone();
        intent.state = GameState::Uninstalling;
        intent.last_error = None;
        intent.revision += 1;
        let intent = self.persist_put(intent)?;

        match backend.uninstall(&intent) {
            Ok(()) => {
                let mut done = intent;
                done.state = GameState::Registered;
                done.revision += 1;
                self.persist_put(done)
                    .map_err(|e| Self::unsaved("uninstall", e))
            }
            Err(e) => Err(self.fail_with(intent, e)),
        }
    }

    /// Lance un jeu installé et prend en charge son processus.
    ///
    /// Le jeu doit être à l'état `Installed` : un jeu découvert chez Lutris devient `Installed` par
    /// `verify`, qui lit son état réel. Un seul processus par jeu : un second lancement reçoit `Busy`.
    /// Le lancement ne change pas l'état de la bibliothèque.
    pub fn launch(&self, id: &str) -> Result<RunStatus, GameError> {
        let (_reservation, game) = self.begin(id)?;
        if game.state != GameState::Installed {
            return Err(GameError::InvalidState {
                op: "launch",
                state: game.state,
            });
        }
        if self.runs.is_active(id) {
            return Err(GameError::Busy(id.to_owned()));
        }
        let backend = self.backend(&game.backend)?;
        let process = backend.launch(&game).map_err(GameError::Backend)?;
        let status = self
            .runs
            .start(id, process)
            .map_err(|_| GameError::Busy(id.to_owned()))?;
        // Lancement comptabilisé seulement après le démarrage du processus : `sessions` compte des
        // sessions réelles. Un échec d'écriture est signalé sans arrêter le jeu, qui tourne déjà.
        let mut next = game.clone();
        next.stats
            .record_launch(status.started_at.unwrap_or_else(now_secs));
        next.revision += 1;
        self.persist_put(next)
            .map_err(|e| Self::unsaved("launch", e))?;
        Ok(status)
    }

    /// État du processus d'un jeu. N'attend pas la fin. Une fin observée est comptabilisée une fois.
    pub fn run_status(&self, id: &str) -> Result<RunStatus, GameError> {
        self.snapshot(id)?;
        let status = self.runs.status(id);
        self.account(id, &status);
        Ok(status)
    }

    /// Arrêt propre : SIGTERM, puis SIGKILL si le délai de grâce expire. Attend la fin bornée par
    /// `STOP_WAIT`. Idempotent si aucun processus ne tourne.
    pub fn stop(&self, id: &str) -> Result<RunStatus, GameError> {
        self.snapshot(id)?;
        let status = self.runs.stop(id, STOP_WAIT);
        self.account(id, &status);
        Ok(status)
    }

    /// Comptabilise une session terminée, une seule fois par lancement.
    ///
    /// Sans effet si le jeu n'existe plus, si le processus ne s'est pas terminé ou si la session est
    /// déjà comptée. Un échec d'écriture n'échoue pas la requête : la session reste à comptabiliser et
    /// sera reprise à l'observation suivante.
    fn account(&self, id: &str, status: &RunStatus) {
        if status.phase != RunPhase::Exited {
            return;
        }
        let Some(started) = status.started_at else {
            return;
        };
        if self.lock().accounted.get(id).copied() == Some(started) {
            return;
        }
        let Some(game) = self.lock().library.get(id).cloned() else {
            return;
        };
        let ended_at = now_secs();
        let played = ended_at.saturating_sub(started);
        let mut next = game;
        next.stats
            .record_session(played, ended_at, status.exit_code);
        next.revision += 1;
        if self.persist_put(next).is_ok() {
            self.lock().accounted.insert(id.to_owned(), started);
        }
    }

    /// Chemin du fichier de bibliothèque (diagnostic). Vide si le stockage n'est pas un fichier.
    pub fn library_path(&self) -> &Path {
        &self.library_path
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
