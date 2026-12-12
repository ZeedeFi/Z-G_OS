//! Outils partagés par les tests d'intégration : serveur sur socket réel dans un répertoire privé.
#![allow(dead_code)]

use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use zos_crypto::Keyring;
use zos_transport::client::Client;
use zos_transport::server::{self, Limits};

/// Répertoire privé (0700) propre à un test.
pub fn test_dir(name: &str) -> PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("zos-it-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&dir);
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .unwrap();
    dir
}

/// Démarre un serveur avec les bornes données. Renvoie (socket, trousseau).
pub async fn start(name: &str, limits: Limits) -> (PathBuf, PathBuf) {
    start_with_library(name, limits, None).await
}

/// Démarre un serveur sur une bibliothèque préparée à l'avance (fichier `library.json` fourni).
pub async fn start_with_library(
    name: &str,
    limits: Limits,
    library: Option<&str>,
) -> (PathBuf, PathBuf) {
    let dir = test_dir(name);
    let keyring = dir.join("keyring.json");
    Keyring::load_or_create(&keyring).unwrap();
    let socket = dir.join("api.sock");
    let listener = server::bind(&socket).await.unwrap();
    let data_dir = dir.join("data");
    if let Some(text) = library {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&data_dir)
            .unwrap();
        fs::write(data_dir.join("library.json"), text).unwrap();
    }
    let cfg = zos_modules::ModuleConfig { data_dir };
    let dispatcher = Arc::new(zos_modules::default_dispatcher(&cfg).unwrap());
    tokio::spawn(server::serve(listener, dispatcher, keyring.clone(), limits));
    (socket, keyring)
}

/// Client authentifié avec la clé active du trousseau.
pub async fn connect(socket: &Path, keyring: &Path) -> Client {
    let ring = Keyring::load(keyring).unwrap();
    let entry = ring.active().unwrap();
    Client::connect(socket, &entry.id, &entry.secret)
        .await
        .expect("connexion établie")
}
