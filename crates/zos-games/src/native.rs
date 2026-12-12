//! Backend natif : chaque jeu vit dans `<racine>/<identifiant>`. Toutes les opérations sont confinées à la racine.

use std::fs::{self, DirBuilder, File};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use crate::backend::{BackendError, GameBackend, Observed};
use crate::model::{valid_game_id, Game};

/// Fichier posé par `prepare` : son absence ou sa présence seule ne compte pas comme installation.
pub const PREPARED_MARKER: &str = ".zos-prepared";

pub struct NativeBackend {
    root: PathBuf,
}

impl NativeBackend {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Dossier du jeu, après contrôle de confinement : identifiant valide, dossier direct de la racine,
    /// et aucun lien symbolique à l'emplacement.
    fn game_dir(&self, game: &Game) -> Result<PathBuf, BackendError> {
        if !valid_game_id(&game.id) {
            return Err(BackendError::Refused("identifiant de jeu invalide".into()));
        }
        let dir = self.root.join(&game.id);
        if dir.parent() != Some(self.root.as_path()) {
            return Err(BackendError::Refused(
                "emplacement hors de la racine".into(),
            ));
        }
        if let Ok(meta) = fs::symlink_metadata(&dir) {
            if meta.file_type().is_symlink() {
                return Err(BackendError::Refused("lien symbolique refusé".into()));
            }
        }
        Ok(dir)
    }
}

impl GameBackend for NativeBackend {
    fn name(&self) -> &'static str {
        "native"
    }

    fn available(&self) -> bool {
        self.root.is_dir()
    }

    fn location(&self, game: &Game) -> Option<PathBuf> {
        self.game_dir(game).ok()
    }

    fn observe(&self, game: &Game) -> Result<Observed, BackendError> {
        let dir = self.game_dir(game)?;
        match fs::symlink_metadata(&dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Observed::Absent),
            Err(e) => Err(e.into()),
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                Err(BackendError::Refused("emplacement non fiable".into()))
            }
            Ok(_) => {
                for entry in fs::read_dir(&dir)? {
                    if entry?.file_name() != PREPARED_MARKER {
                        return Ok(Observed::Content);
                    }
                }
                Ok(Observed::MarkerOnly)
            }
        }
    }

    fn prepare(&self, game: &Game) -> Result<(), BackendError> {
        let dir = self.game_dir(game)?;
        DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        File::create(dir.join(PREPARED_MARKER))?;
        Ok(())
    }

    fn verify(&self, game: &Game) -> Result<bool, BackendError> {
        let dir = self.game_dir(game)?;
        if !dir.is_dir() {
            return Ok(false);
        }
        // Présence d'au moins un fichier autre que le marqueur de préparation.
        for entry in fs::read_dir(&dir)? {
            if entry?.file_name() != PREPARED_MARKER {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn uninstall(&self, game: &Game) -> Result<(), BackendError> {
        let dir = self.game_dir(game)?;
        match fs::symlink_metadata(&dir) {
            Ok(meta) if meta.is_dir() => fs::remove_dir_all(&dir)?,
            Ok(_) => {
                return Err(BackendError::Refused(
                    "l'emplacement n'est pas un dossier".into(),
                ))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::GameState;
    use std::os::unix::fs::symlink;

    fn game(id: &str) -> Game {
        Game {
            id: id.into(),
            title: "T".into(),
            backend: "native".into(),
            backend_ref: None,
            state: GameState::Registered,
            last_error: None,
            revision: 0,
            stats: Default::default(),
        }
    }

    fn root(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("zos-native-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn observation_des_trois_cas() {
        let r = root("observe");
        let b = NativeBackend::new(&r);
        let g = game("observe-jeu");
        assert_eq!(b.observe(&g).unwrap(), Observed::Absent);
        b.prepare(&g).unwrap();
        assert_eq!(b.observe(&g).unwrap(), Observed::MarkerOnly);
        fs::write(r.join("observe-jeu").join("c.bin"), b"x").unwrap();
        assert_eq!(b.observe(&g).unwrap(), Observed::Content);
        fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn observation_refuse_un_lien_symbolique() {
        let r = root("observe-link");
        let outside = root("observe-link-target");
        symlink(&outside, r.join("lien")).unwrap();
        let b = NativeBackend::new(&r);
        assert!(matches!(
            b.observe(&game("lien")),
            Err(BackendError::Refused(_))
        ));
        fs::remove_dir_all(&r).unwrap();
        fs::remove_dir_all(&outside).unwrap();
    }

    #[test]
    fn cycle_prepare_verify_uninstall() {
        let r = root("cycle");
        let b = NativeBackend::new(&r);
        let g = game("celeste");
        assert_eq!(b.location(&g), Some(r.join("celeste")));
        b.prepare(&g).unwrap();
        assert!(!b.verify(&g).unwrap(), "seul le marqueur : pas installé");
        fs::write(r.join("celeste").join("Celeste.exe"), b"x").unwrap();
        assert!(b.verify(&g).unwrap());
        b.uninstall(&g).unwrap();
        assert!(!r.join("celeste").exists());
        b.uninstall(&g).unwrap(); // idempotent
        fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn identifiants_hostiles_refuses() {
        let r = root("hostile");
        let b = NativeBackend::new(&r);
        for id in ["../escape", "a/b", "-x", ""] {
            assert!(b.prepare(&game(id)).is_err(), "{id}");
            assert!(b.location(&game(id)).is_none(), "{id}");
        }
        fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn lien_symbolique_refuse() {
        let r = root("symlink");
        let outside = root("symlink-target");
        symlink(&outside, r.join("evil")).unwrap();
        let b = NativeBackend::new(&r);
        assert!(matches!(
            b.uninstall(&game("evil")),
            Err(BackendError::Refused(_))
        ));
        assert!(outside.is_dir(), "la cible du lien n'a pas été touchée");
        fs::remove_dir_all(&r).unwrap();
        fs::remove_dir_all(&outside).unwrap();
    }
}
