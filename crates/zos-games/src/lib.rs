//! GameManager : bibliothèque de jeux, machine d'états et backends de gestion.
//!
//! Indépendant du protocole ACS et de toute plateforme. Les backends implémentent le trait `GameBackend`.
//! Le backend natif est fourni ici. Le backend Lutris est un adaptateur dans `zos-modules`, qui s'appuie
//! uniquement sur `zos-lutris`.
//!
//! `LibraryStorage` est une abstraction interne d'écriture du fichier de bibliothèque. Ce n'est pas une
//! boutique de jeux : Z-G OS n'achète ni ne télécharge de jeux.

pub mod backend;
pub mod library;
pub mod manager;
pub mod model;
pub mod native;
pub mod session;
pub mod supervisor;

pub use backend::{BackendError, GameBackend, Observed};
pub use library::{JsonStorage, Library, LibraryError, LibraryStorage, FILE_VERSION, LIBRARY_KIND};
pub use manager::{GameError, GameManager};
pub use model::{
    valid_backend, valid_backend_ref, valid_game_id, valid_title, Game, GameState, GameStats,
};
pub use native::NativeBackend;
pub use session::{LaunchedProcess, ProcessExit, SystemProcess};
pub use supervisor::{AlreadyRunning, RunPhase, RunRegistry, RunStatus};
