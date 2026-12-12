//! Installation et désinstallation du paquet Lutris : commandes préparées, jamais exécutées ici.
//!
//! Lutris installe et désinstalle ses jeux lui-même : Z-OS_API ne remplace pas LGH. Ces fonctions
//! ne couvrent que le paquet système qui fournit Lutris, et seulement le paquet officiel `lutris`.
//!
//! Aucune commande n'est lancée par ce module : il produit l'argumentaire exact, que l'appelant
//! exécute avec les droits nécessaires. Aucun shell n'est utilisé, aucune option n'est ajoutée par
//! l'utilisateur.
//!
//! **Non vérifié** : l'exécution réelle demande les droits d'administration et un gestionnaire de
//! paquets réel. Absents de l'environnement de développement.

use crate::detector::PACKAGE_NAME;
use crate::state::PackageManager;

/// Commande complète, sans shell : programme et arguments séparés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageCommand {
    pub program: String,
    pub args: Vec<String>,
}

impl PackageCommand {
    /// Forme lisible, pour le diagnostic et la documentation. Jamais exécutée telle quelle.
    pub fn display(&self) -> String {
        let mut out = self.program.clone();
        for a in &self.args {
            out.push(' ');
            out.push_str(a);
        }
        out
    }
}

/// Vrai si le nom de paquet est le paquet officiel accepté par la détection.
pub fn is_official_package(name: &str) -> bool {
    name == PACKAGE_NAME
}

/// Commande d'installation du paquet Lutris. `None` pour tout autre nom que `lutris`.
///
/// - Debian/Ubuntu : `apt-get install --yes --no-install-recommends lutris`
/// - Arch          : `pacman -S --noconfirm --needed lutris`
/// - Fedora        : `dnf install --assumeyes lutris`
pub fn install(manager: PackageManager, name: &str) -> Option<PackageCommand> {
    if !is_official_package(name) {
        return None;
    }
    let (program, args) = match manager {
        PackageManager::Dpkg => (
            "apt-get",
            vec!["install", "--yes", "--no-install-recommends", PACKAGE_NAME],
        ),
        PackageManager::Pacman => (
            "pacman",
            vec!["-S", "--noconfirm", "--needed", PACKAGE_NAME],
        ),
        PackageManager::Rpm => ("dnf", vec!["install", "--assumeyes", PACKAGE_NAME]),
    };
    Some(PackageCommand {
        program: program.to_owned(),
        args: args.into_iter().map(str::to_owned).collect(),
    })
}

/// Commande de désinstallation du paquet Lutris. `None` pour tout autre nom que `lutris`.
///
/// Aucune option `--purge` et aucune suppression de données : les jeux, la base `pga.db` et les
/// fichiers de configuration de l'utilisateur ne sont jamais touchés.
pub fn remove(manager: PackageManager, name: &str) -> Option<PackageCommand> {
    if !is_official_package(name) {
        return None;
    }
    let (program, args) = match manager {
        PackageManager::Dpkg => ("apt-get", vec!["remove", "--yes", PACKAGE_NAME]),
        PackageManager::Pacman => ("pacman", vec!["-R", "--noconfirm", PACKAGE_NAME]),
        PackageManager::Rpm => ("dnf", vec!["remove", "--assumeyes", PACKAGE_NAME]),
    };
    Some(PackageCommand {
        program: program.to_owned(),
        args: args.into_iter().map(str::to_owned).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installation_par_gestionnaire() {
        assert_eq!(
            install(PackageManager::Dpkg, "lutris").unwrap().display(),
            "apt-get install --yes --no-install-recommends lutris"
        );
        assert_eq!(
            install(PackageManager::Pacman, "lutris").unwrap().display(),
            "pacman -S --noconfirm --needed lutris"
        );
        assert_eq!(
            install(PackageManager::Rpm, "lutris").unwrap().display(),
            "dnf install --assumeyes lutris"
        );
    }

    #[test]
    fn desinstallation_sans_toucher_aux_donnees() {
        for (manager, expected) in [
            (PackageManager::Dpkg, "apt-get remove --yes lutris"),
            (PackageManager::Pacman, "pacman -R --noconfirm lutris"),
            (PackageManager::Rpm, "dnf remove --assumeyes lutris"),
        ] {
            let cmd = remove(manager, "lutris").unwrap();
            assert_eq!(cmd.display(), expected);
            assert!(cmd.args.iter().all(|a| !a.contains("purge")));
            assert!(cmd.args.iter().all(|a| !a.starts_with("--remove-home")));
        }
    }

    #[test]
    fn autres_paquets_refuses() {
        for name in ["lutris-git", "lutris-free", "", "Lutris"] {
            for manager in [
                PackageManager::Dpkg,
                PackageManager::Pacman,
                PackageManager::Rpm,
            ] {
                assert!(install(manager, name).is_none(), "{name:?}");
                assert!(remove(manager, name).is_none(), "{name:?}");
            }
        }
    }
}
