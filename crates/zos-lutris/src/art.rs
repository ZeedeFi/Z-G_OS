//! Résolution **lecture seule** des illustrations locales de Lutris 0.5.23.
//!
//! Lutris ne stocke pas les images dans `pga.db` : il les télécharge ou les reçoit de l'utilisateur,
//! puis les place dans des dossiers conventionnés. Ce module ne fait que résoudre ces chemins ; il
//! ne télécharge rien, ne copie rien et ne garantit pas l'existence d'un fichier. Un chemin renvoyé
//! avec `exists = false` est une convention de Lutris, pas une affirmation de présence.
//!
//! Sources vérifiées : `settings.py:40-44`, `util/resources.py:6-18`, `services/base.py:37-74`,
//! `services/service_media.py:87-96`.

use std::path::PathBuf;

use crate::discovery::LutrisPaths;
use crate::env::Environment;

/// Type d'illustration, tel qu'exposé par le registre ACS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtKind {
    Coverart,
    Banner,
    Icon,
}

impl ArtKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ArtKind::Coverart => "coverart",
            ArtKind::Banner => "banner",
            ArtKind::Icon => "icon",
        }
    }

    /// Tous les types exposés, dans un ordre stable.
    pub const ALL: [ArtKind; 3] = [ArtKind::Coverart, ArtKind::Banner, ArtKind::Icon];
}

/// Chemin résolu pour un type d'illustration et un slug Lutris.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtPath {
    pub kind: ArtKind,
    pub slug: String,
    pub path: PathBuf,
    /// Vrai seulement si le fichier a réellement été trouvé sur le disque.
    pub exists: bool,
}

/// Slug Lutris acceptable pour une résolution de chemin : aucune traversée de répertoire n'est
/// possible. Ce contrôle est purement local et ne modifie pas le slug de Lutris.
pub fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 128
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Résout le premier chemin existant, ou le premier chemin conventionnel si aucun fichier n'est
/// présent. `None` si le slug est invalide : aucun chemin n'est alors fabriqué.
pub fn resolve(
    env: &dyn Environment,
    paths: &LutrisPaths,
    slug: &str,
    kind: ArtKind,
) -> Option<ArtPath> {
    if !valid_slug(slug) {
        return None;
    }
    let candidates: Vec<PathBuf> = match kind {
        ArtKind::Coverart => [".jpg", ".png"]
            .iter()
            .map(|ext| paths.coverart_dir().join(format!("{slug}{ext}")))
            .collect(),
        ArtKind::Banner => [".jpg", ".png"]
            .iter()
            .map(|ext| paths.banners_dir().join(format!("{slug}{ext}")))
            .collect(),
        ArtKind::Icon => vec![paths.icons_dir().join(format!("lutris_{slug}.png"))],
    };
    let first = candidates.first()?.clone();
    let found = candidates.iter().find(|p| env.is_file(p)).cloned();
    let (path, exists) = match found {
        Some(path) => (path, true),
        None => (first, false),
    };
    Some(ArtPath {
        kind,
        slug: slug.to_owned(),
        path,
        exists,
    })
}

/// Résout les trois types dans l'ordre coverart, banner, icône. Les slugs invalides sont omis.
pub fn resolve_all(env: &dyn Environment, paths: &LutrisPaths, slug: &str) -> Vec<ArtPath> {
    ArtKind::ALL
        .iter()
        .filter_map(|kind| resolve(env, paths, slug, *kind))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeEnv;
    use std::path::Path;

    fn paths() -> LutrisPaths {
        LutrisPaths {
            config_dir: PathBuf::from("/home/u/.local/share/lutris"),
            data_dir: PathBuf::from("/home/u/.local/share/lutris"),
            db_path: PathBuf::from("/home/u/.local/share/lutris/pga.db"),
            data_home: PathBuf::from("/home/u/.local/share"),
        }
    }

    #[test]
    fn conventions_de_nommage_de_lutris_0523() {
        let env = FakeEnv::default();
        let paths = paths();
        let cover = resolve(&env, &paths, "celeste", ArtKind::Coverart).unwrap();
        assert_eq!(
            cover.path,
            Path::new("/home/u/.local/share/lutris/coverart/celeste.jpg")
        );
        assert!(!cover.exists, "aucun fichier simulé : rien n'est inventé");
        let banner = resolve(&env, &paths, "celeste", ArtKind::Banner).unwrap();
        assert_eq!(
            banner.path,
            Path::new("/home/u/.local/share/lutris/banners/celeste.jpg")
        );
        let icon = resolve(&env, &paths, "celeste", ArtKind::Icon).unwrap();
        assert_eq!(
            icon.path,
            Path::new("/home/u/.local/share/icons/hicolor/128x128/apps/lutris_celeste.png")
        );
    }

    #[test]
    fn premier_fichier_existant_est_choisi() {
        let png = "/home/u/.local/share/lutris/coverart/celeste.png";
        let env = FakeEnv::default().with_file(png, "image");
        let found = resolve(&env, &paths(), "celeste", ArtKind::Coverart).unwrap();
        assert_eq!(found.path, Path::new(png));
        assert!(found.exists);
        let all = resolve_all(&env, &paths(), "celeste");
        assert_eq!(all.len(), 3);
        assert!(all[0].exists);
        assert!(!all[1].exists);
    }

    #[test]
    fn slug_invalide_refuse_sans_chemin() {
        let env = FakeEnv::default();
        for slug in ["", "..", "a/b", "a.b", "../celeste"] {
            assert_eq!(
                resolve(&env, &paths(), slug, ArtKind::Coverart),
                None,
                "{slug:?}"
            );
        }
    }
}
