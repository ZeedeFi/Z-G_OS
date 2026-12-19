//! Accès à l'environnement (PATH, système de fichiers, os-release) derrière un trait, pour les tests.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub trait Environment: Send + Sync {
    /// Répertoires du PATH, dans l'ordre. Les entrées relatives sont ignorées.
    fn path_entries(&self) -> Vec<PathBuf>;
    fn is_executable(&self, path: &Path) -> bool;
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf>;
    fn read_os_release(&self) -> io::Result<String>;
    /// Variable d'environnement. Absente par défaut : les doublures ne lisent jamais l'env réel.
    fn var(&self, _name: &str) -> Option<String> {
        None
    }
    /// Contenu d'un fichier de configuration. Absent par défaut.
    fn read_file(&self, _path: &Path) -> io::Result<String> {
        Err(io::Error::from(io::ErrorKind::NotFound))
    }
    /// Vrai si `path` est un dossier existant. Sert au repli `CONFIG_DIR` de Lutris 0.5.23,
    /// qui ne prend `$XDG_CONFIG_HOME/lutris` que si ce dossier existe déjà.
    fn is_dir(&self, _path: &Path) -> bool {
        false
    }
    /// Vrai si `path` est un fichier régulier existant. Sert à distinguer un chemin d'illustration
    /// réellement présent d'un simple chemin calculé ; absent par défaut dans les doublures.
    fn is_file(&self, _path: &Path) -> bool {
        false
    }
    /// Noms des entrées d'un dossier. Absent par défaut : aucune liste n'est inventée.
    fn list_dir(&self, _path: &Path) -> Vec<PathBuf> {
        Vec::new()
    }
    /// Écrit un fichier complet. Indisponible par défaut : une doublure qui n'écrit pas ne peut pas
    /// laisser croire qu'une écriture a eu lieu.
    fn write_file(&self, _path: &Path, _content: &str) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
    /// Renomme un fichier. Dans le même dossier, c'est le remplacement atomique.
    fn rename(&self, _from: &Path, _to: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// Implémentation réelle. Lecture seule.
pub struct SystemEnvironment;

/// Ne garde que les entrées absolues du PATH : une entrée relative permettrait de lancer
/// un exécutable du répertoire courant.
pub fn absolute_path_entries(path_var: &str) -> Vec<PathBuf> {
    std::env::split_paths(path_var)
        .filter(|p| p.is_absolute())
        .collect()
}

impl Environment for SystemEnvironment {
    fn path_entries(&self) -> Vec<PathBuf> {
        std::env::var("PATH")
            .map(|p| absolute_path_entries(&p))
            .unwrap_or_default()
    }

    fn is_executable(&self, path: &Path) -> bool {
        fs::metadata(path)
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        fs::canonicalize(path)
    }

    fn read_os_release(&self) -> io::Result<String> {
        fs::read_to_string("/etc/os-release").or_else(|_| fs::read_to_string("/usr/lib/os-release"))
    }

    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn read_file(&self, path: &Path) -> io::Result<String> {
        fs::read_to_string(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
    }

    fn is_file(&self, path: &Path) -> bool {
        fs::metadata(path).map(|m| m.is_file()).unwrap_or(false)
    }

    fn list_dir(&self, path: &Path) -> Vec<PathBuf> {
        match fs::read_dir(path) {
            Ok(entries) => entries.flatten().map(|e| e.path()).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Écrit puis synchronise sur disque (`fsync`) : le `rename` qui suit ne peut pas publier un
    /// contenu resté dans le cache du noyau si la machine s'arrête.
    fn write_file(&self, path: &Path, content: &str) -> io::Result<()> {
        use std::io::Write;
        let mut file = fs::File::create(path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }
}

/// Répertoires système vérifiés après le PATH.
///
/// Debian et Ubuntu installent les jeux dans `/usr/games` et le paquet officiel Lutris y place son
/// binaire. Ce répertoire est dans le PATH d'une session de bureau, mais pas toujours dans celui
/// d'un service lancé par systemd. Ces chemins fixes évitent une fausse réponse `NotInstalled`.
/// `/snap/bin` est inclus pour que l'installation Snap soit reconnue et refusée explicitement.
pub const SYSTEM_BINARY_DIRS: &[&str] = &["/usr/local/bin", "/usr/bin", "/usr/games", "/snap/bin"];

/// Recherche le premier exécutable `name` dans le PATH, puis dans `SYSTEM_BINARY_DIRS`.
/// Renvoie le chemin tel qu'il est construit, sans résolution de lien.
pub fn find_executable(env: &dyn Environment, name: &str) -> Option<PathBuf> {
    let from_path = env.path_entries().into_iter().map(|dir| dir.join(name));
    let from_system = SYSTEM_BINARY_DIRS
        .iter()
        .map(|dir| Path::new(dir).join(name));
    from_path
        .chain(from_system)
        .find(|candidate| env.is_executable(candidate))
}
