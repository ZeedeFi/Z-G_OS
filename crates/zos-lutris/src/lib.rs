//! Intégration Lutris de Z-OS_API : détection de l'installation (cette étape).
//!
//! Garanties :
//! - aucune lecture de la base de Lutris, aucune écriture, aucune exécution de Lutris ;
//! - aucun shell, délais bornés, sorties bornées ;
//! - seuls les paquets officiels `lutris` sont acceptés, sur Debian, Ubuntu, Arch et Fedora ;
//! - Flatpak et Snap refusés avant toute requête de paquet ;
//! - `/proc` est lu, jamais écrit : aucune ancre de jeu n'est inventée, aucun processus étranger
//!   n'est adopté ni signalé.

pub mod art;
pub mod catalog;
pub mod config;
pub mod detector;
pub mod discovery;
pub mod env;
pub mod fakes;
pub mod launcher;
pub mod os_release;
pub mod owner;
pub mod packages;
pub mod process;
pub mod procs;
pub mod runner;
pub mod state;
pub mod version;

pub use art::{resolve as resolve_art, resolve_all as resolve_all_art, ArtKind, ArtPath};
pub use catalog::{
    discover_dependencies, discover_runners, discover_runtimes, Dependency, Runner,
    RunnerDefinition, RunnerSource, RuntimeComponent,
};
pub use config::{ConfigError, GameConfig};
pub use detector::{LutrisDetector, BINARY_NAME, PACKAGE_NAME};
pub use discovery::{
    discover, discover_with_timeout, rename_game, DiscoveryError, GameCategory, LutrisGame,
    LutrisPaths, DB_BUSY_TIMEOUT, KNOWN_COLUMNS,
};
pub use env::{Environment, SystemEnvironment};
pub use launcher::{check_binary, child_environment, parse_game_ref, run_game_uri};
pub use packages::{install, remove, PackageCommand};
pub use process::LutrisProcess;
pub use procs::{
    exit_code, return_code_paths, valid_uuid, ProcInfo, ProcTable, LEGACY_EXIT_PREFIX,
    RETURN_CODE_ENV, RETURN_CODE_PREFIX, UUID_ENV,
};
pub use runner::{CommandOutput, CommandRunner, RunError, SystemRunner};
pub use state::{
    DetectionReport, Distro, InstallKind, LutrisInstall, LutrisState, PackageInfo, PackageManager,
};
