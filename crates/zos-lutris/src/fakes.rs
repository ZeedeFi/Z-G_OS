//! Doublures de test : environnement et exécution de commandes simulés. Aucune lecture réelle.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use crate::env::Environment;
use crate::runner::{CommandOutput, CommandRunner, RunError};

#[derive(Default)]
pub struct FakeEnv {
    pub path_dirs: Vec<PathBuf>,
    /// Chemin tel qu'il apparaît dans le PATH -> chemin réel après résolution des liens.
    pub executables: BTreeMap<PathBuf, PathBuf>,
    pub os_release: Option<String>,
    /// Variables d'environnement simulées (`HOME`, `XDG_*`).
    pub vars: BTreeMap<String, String>,
    /// Fichiers lisibles simulés (chemin -> contenu).
    pub files: BTreeMap<PathBuf, String>,
    /// Dossiers existants simulés.
    pub dirs: BTreeSet<PathBuf>,
    /// Entrées simulées d'un dossier (chemin -> enfants).
    pub dir_entries: BTreeMap<PathBuf, Vec<PathBuf>>,
    /// Écritures simulées : `Some` = contenu écrit, `None` = fichier supprimé ou déplacé.
    pub overlay: Mutex<BTreeMap<PathBuf, Option<String>>>,
}

impl FakeEnv {
    pub fn with_var(mut self, name: &str, value: &str) -> Self {
        self.vars.insert(name.to_owned(), value.to_owned());
        self
    }

    pub fn with_file(mut self, path: &str, content: &str) -> Self {
        self.files.insert(PathBuf::from(path), content.to_owned());
        self
    }

    pub fn with_dir(mut self, path: &str) -> Self {
        self.dirs.insert(PathBuf::from(path));
        self
    }

    pub fn with_entries(mut self, path: &str, entries: &[&str]) -> Self {
        let dir = PathBuf::from(path);
        self.dirs.insert(dir.clone());
        let children = entries.iter().map(|entry| dir.join(entry)).collect();
        self.dir_entries.insert(dir, children);
        self
    }
}

impl Environment for FakeEnv {
    fn path_entries(&self) -> Vec<PathBuf> {
        self.path_dirs.clone()
    }
    fn is_executable(&self, path: &Path) -> bool {
        self.executables.contains_key(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.executables
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
    fn read_os_release(&self) -> io::Result<String> {
        self.os_release
            .clone()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
    fn var(&self, name: &str) -> Option<String> {
        self.vars.get(name).cloned()
    }
    fn read_file(&self, path: &Path) -> io::Result<String> {
        if let Some(entry) = self.overlay().get(path) {
            return entry
                .clone()
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound));
        }
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
    fn is_dir(&self, path: &Path) -> bool {
        self.dirs.contains(path)
    }
    fn is_file(&self, path: &Path) -> bool {
        if self.overlay().contains_key(path) {
            return self.visible(path).is_some();
        }
        self.files.contains_key(path)
    }
    fn list_dir(&self, path: &Path) -> Vec<PathBuf> {
        self.dir_entries.get(path).cloned().unwrap_or_default()
    }
    fn write_file(&self, path: &Path, content: &str) -> io::Result<()> {
        self.overlay()
            .insert(path.to_path_buf(), Some(content.to_owned()));
        Ok(())
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let mut overlay = self.overlay();
        let content = match overlay.get(from) {
            Some(entry) => entry.clone(),
            None => self.files.get(from).cloned(),
        };
        let content = content.ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        overlay.insert(from.to_path_buf(), None);
        overlay.insert(to.to_path_buf(), Some(content));
        Ok(())
    }
}

impl FakeEnv {
    /// État des écritures simulées, verrouillé : `None` signifie supprimé ou renommé.
    fn overlay(&self) -> std::sync::MutexGuard<'_, BTreeMap<PathBuf, Option<String>>> {
        self.overlay.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Contenu actuellement visible pour `path`, écritures comprises.
    pub fn visible(&self, path: &Path) -> Option<String> {
        match self.overlay().get(path) {
            Some(entry) => entry.clone(),
            None => self.files.get(path).cloned(),
        }
    }
}

/// Réponses programmées, indexées par `programme premier-argument`. Un programme non programmé
/// renvoie `RunError::NotFound` (comme un gestionnaire de paquets absent).
#[derive(Default)]
pub struct FakeRunner {
    responses: BTreeMap<String, Result<CommandOutput, RunError>>,
    calls: Mutex<Vec<String>>,
}

impl FakeRunner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn respond(mut self, key: &str, status: i32, stdout: &str) -> Self {
        self.responses.insert(
            key.to_owned(),
            Ok(CommandOutput {
                status,
                stdout: stdout.to_owned(),
            }),
        );
        self
    }

    pub fn fail(mut self, key: &str, err: RunError) -> Self {
        self.responses.insert(key.to_owned(), Err(err));
        self
    }

    /// Clés des appels effectués, dans l'ordre.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

impl CommandRunner for FakeRunner {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        _timeout: Duration,
    ) -> Result<CommandOutput, RunError> {
        let key = format!("{program} {}", args.first().copied().unwrap_or(""));
        self.calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(key.clone());
        self.responses
            .get(&key)
            .cloned()
            .unwrap_or(Err(RunError::NotFound))
    }
}
