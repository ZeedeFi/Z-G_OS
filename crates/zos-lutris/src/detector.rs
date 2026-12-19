//! LutrisDetector : identifie une installation Lutris de paquet système. Ne lit jamais la base de Lutris,
//! n'exécute jamais Lutris, n'installe rien, ne modifie rien.

use std::path::{Path, PathBuf};

use crate::env::{find_executable, Environment, SystemEnvironment};
use crate::os_release::{distro_from_family, parse_id, parse_id_like, sanitize_id};
use crate::owner::{query_owner, OwnerLookup};
use crate::runner::{CommandRunner, SystemRunner};
use crate::state::{DetectionReport, Distro, InstallKind, LutrisInstall, LutrisState};
use crate::version::is_validated;

pub const BINARY_NAME: &str = "lutris";
pub const PACKAGE_NAME: &str = "lutris";

pub struct LutrisDetector {
    env: Box<dyn Environment>,
    runner: Box<dyn CommandRunner>,
}

impl LutrisDetector {
    pub fn new(env: Box<dyn Environment>, runner: Box<dyn CommandRunner>) -> Self {
        Self { env, runner }
    }

    /// Détecteur réel : système de fichiers, PATH et gestionnaires de paquets de la machine.
    pub fn system() -> Self {
        Self::new(Box::new(SystemEnvironment), Box::new(SystemRunner))
    }

    /// Emplacements Lutris (configuration, `pga.db`) pour cet environnement. Aucune lecture.
    pub fn paths(&self) -> Option<crate::discovery::LutrisPaths> {
        crate::discovery::LutrisPaths::resolve(self.env.as_ref())
    }

    /// Environnement utilisé par le détecteur. Permet à la couche ACS de lire et d'écrire les
    /// fichiers de jeu avec exactement le même environnement que la détection (et les mêmes
    /// doublures en test).
    pub fn environment(&self) -> &dyn Environment {
        self.env.as_ref()
    }

    /// Exécuteur de requêtes du détecteur : mêmes doublures en test, mêmes commandes bornées en
    /// production. Aucune différence de comportement entre la détection et l'inventaire.
    pub fn command_runner(&self) -> &dyn CommandRunner {
        self.runner.as_ref()
    }

    /// Contrôle du binaire avant lancement : chemin absolu, exécutable, inchangé depuis la détection.
    pub fn check_binary(&self, path: &Path) -> Result<(), String> {
        crate::launcher::check_binary(path, self.env.as_ref())
    }

    pub fn detect(&self) -> DetectionReport {
        let os_release = self.env.read_os_release().ok();
        let distribution_id = os_release
            .as_deref()
            .and_then(parse_id)
            .and_then(|id| sanitize_id(&id));
        // `ID_LIKE` accepte les dérivés d'Ubuntu et Debian ; l'identifiant exact reste prioritaire.
        let id_like = os_release.as_deref().map(parse_id_like).unwrap_or_default();
        let distro = distribution_id
            .as_deref()
            .and_then(|id| distro_from_family(id, &id_like));
        let (state, binary_path) = self.evaluate(distro);
        DetectionReport {
            state,
            distribution_id,
            binary_path,
        }
    }

    fn evaluate(&self, distro: Option<Distro>) -> (LutrisState, Option<PathBuf>) {
        let Some(found) = find_executable(self.env.as_ref(), BINARY_NAME) else {
            return (LutrisState::NotInstalled, None);
        };
        let Ok(real) = self.env.canonicalize(&found) else {
            // Lien cassé : l'exécutable n'existe pas réellement.
            return (LutrisState::NotInstalled, None);
        };

        // Les chemins Flatpak et Snap sont refusés avant toute requête de paquet.
        if let Some(kind) = kind_from_path(&found, &real) {
            return (LutrisState::UnsupportedInstallType { kind }, Some(real));
        }

        let Some(distro) = distro else {
            return (
                LutrisState::UnsupportedInstallType {
                    kind: InstallKind::UnknownDistribution,
                },
                Some(real),
            );
        };

        let package = match query_owner(self.runner.as_ref(), distro.package_manager(), &real) {
            OwnerLookup::Owned(p) => p,
            OwnerLookup::NotOwned => {
                return (
                    LutrisState::UnsupportedInstallType {
                        kind: InstallKind::Unowned,
                    },
                    Some(real),
                )
            }
            OwnerLookup::ManagerUnavailable => {
                return (
                    LutrisState::UnsupportedInstallType {
                        kind: InstallKind::ManagerUnavailable,
                    },
                    Some(real),
                )
            }
            OwnerLookup::QueryFailed(_) => {
                return (
                    LutrisState::UnsupportedInstallType {
                        kind: InstallKind::QueryFailed,
                    },
                    Some(real),
                )
            }
        };

        if package.name != PACKAGE_NAME {
            return (
                LutrisState::UnsupportedPackage { name: package.name },
                Some(real),
            );
        }

        if !is_validated(&package.upstream) {
            return (
                LutrisState::UnvalidatedVersion {
                    version: package.version,
                },
                Some(real),
            );
        }

        (
            LutrisState::Available(LutrisInstall {
                binary: real.clone(),
                package,
            }),
            Some(real),
        )
    }
}

/// Type d'installation déduit des chemins. `None` si rien d'interdit n'apparaît.
pub fn kind_from_path(found: &Path, real: &Path) -> Option<InstallKind> {
    for p in [found, real] {
        let s = p.to_string_lossy();
        if s.contains("/flatpak/") || s.contains("/.var/app/") {
            return Some(InstallKind::Flatpak);
        }
        if s.starts_with("/snap/") || s.contains("/snapd/") {
            return Some(InstallKind::Snap);
        }
    }
    None
}
