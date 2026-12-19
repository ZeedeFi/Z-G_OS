//! Modules fonctionnels de Z-OS_API. Chaque module expose un ou plusieurs handlers ACS.

pub mod cache;
pub mod core_ops;
pub mod games;
pub mod lutris;
pub mod lutris_config;
pub mod lutris_inventory;
pub mod process;
pub mod storage;
pub mod system;

use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use zos_dispatch::Dispatcher;
use zos_games::{GameBackend, GameManager, NativeBackend};
use zos_lutris::LutrisDetector;

/// Intervalle d'échantillonnage du SystemMonitor.
pub const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

/// Configuration des modules qui stockent des données.
#[derive(Debug, Clone)]
pub struct ModuleConfig {
    /// Répertoire de données : `library.json` et `games/` y sont créés.
    pub data_dir: PathBuf,
}

/// Construit le dispatcher avec tous les modules implémentés.
pub fn default_dispatcher(cfg: &ModuleConfig) -> Result<Dispatcher, String> {
    // Le répertoire de données doit exister avant la première écriture de la bibliothèque.
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&cfg.data_dir)
        .map_err(|e| format!("répertoire de données : {e}"))?;
    let monitor = Arc::new(system::SystemMonitor::start(SAMPLE_INTERVAL));
    // Détecteur Lutris unique : partagé par le backend de bibliothèque et par la requête de statut.
    let lutris_detector = Arc::new(LutrisDetector::system());
    let games = Arc::new(
        GameManager::open(
            cfg.data_dir.join("library.json"),
            vec![
                Box::new(NativeBackend::new(cfg.data_dir.join("games"))) as Box<dyn GameBackend>,
                Box::new(lutris::LutrisGameBackend::new(lutris_detector.clone())),
            ],
        )
        .map_err(|e| e.to_string())?,
    );

    let mut d = Dispatcher::new();
    d.register(Box::new(core_ops::Ping))?;
    d.register(Box::new(system::SystemSnapshot::new(monitor)))?;
    d.register(Box::new(process::ProcessList::new()))?;
    d.register(Box::new(storage::StorageList))?;
    d.register(Box::new(lutris::LutrisStatus::new(lutris_detector.clone())))?;
    d.register(Box::new(lutris::LutrisGames::new(lutris_detector.clone())))?;
    d.register(Box::new(lutris_config::LutrisGameConfig::new(
        lutris_detector.clone(),
    )))?;
    d.register(Box::new(lutris_config::LutrisGameConfigSet::new(
        lutris_detector.clone(),
    )))?;
    d.register(Box::new(lutris_config::LutrisGameRename::new(
        lutris_detector.clone(),
    )))?;
    d.register(Box::new(lutris_inventory::LutrisInventory::new(
        lutris_detector.clone(),
    )))?;
    d.register(Box::new(lutris_inventory::LutrisGameDetails::new(
        lutris_detector,
    )))?;
    for op in [
        games::GameOp::Add,
        games::GameOp::Remove,
        games::GameOp::Get,
        games::GameOp::List,
        games::GameOp::Prepare,
        games::GameOp::Verify,
        games::GameOp::Uninstall,
        games::GameOp::Launch,
        games::GameOp::RunStatus,
        games::GameOp::Stop,
        games::GameOp::Stats,
    ] {
        d.register(Box::new(games::GameHandler::new(op, games.clone())))?;
    }
    Ok(d)
}
