//! Types de la détection Lutris. Aucune lecture de base ici : l'état `DatabaseMissing`, `DatabaseLocked`
//! et `SchemaUnknown` est défini pour l'étape suivante, mais n'est jamais produit par `LutrisDetector`.

use std::path::PathBuf;

/// Distributions supportées.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distro {
    Debian,
    Ubuntu,
    Arch,
    Fedora,
}

/// Gestionnaire de paquets autorisé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageManager {
    Dpkg,
    Pacman,
    Rpm,
}

impl PackageManager {
    pub fn as_str(self) -> &'static str {
        match self {
            PackageManager::Dpkg => "dpkg",
            PackageManager::Pacman => "pacman",
            PackageManager::Rpm => "rpm",
        }
    }
}

/// Paquet propriétaire de l'exécutable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageInfo {
    pub manager: PackageManager,
    /// Nom exact du paquet, tel que retourné par le gestionnaire.
    pub name: String,
    /// Version complète, révision de paquet comprise (ex. `0.5.14-2`).
    pub version: String,
    /// Version amont, sans préfixe d'epoch ni révision (ex. `0.5.14`).
    pub upstream: String,
}

/// Raison d'un type d'installation non supporté, ou type reconnu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// Paquet système officiel attribué à l'exécutable.
    SystemPackage,
    Flatpak,
    Snap,
    /// Exécutable trouvé, mais aucun paquet ne le possède.
    Unowned,
    /// Gestionnaire de paquets attendu pour cette distribution absent du système.
    ManagerUnavailable,
    /// Requête de propriété en échec : délai, sortie inattendue, code de retour inconnu.
    QueryFailed,
    /// Distribution absente de la liste supportée, ou `/etc/os-release` illisible.
    UnknownDistribution,
}

impl InstallKind {
    pub fn as_str(self) -> &'static str {
        match self {
            InstallKind::SystemPackage => "SystemPackage",
            InstallKind::Flatpak => "Flatpak",
            InstallKind::Snap => "Snap",
            InstallKind::Unowned => "Unowned",
            InstallKind::ManagerUnavailable => "ManagerUnavailable",
            InstallKind::QueryFailed => "QueryFailed",
            InstallKind::UnknownDistribution => "UnknownDistribution",
        }
    }
}

/// Installation Lutris acceptée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LutrisInstall {
    /// Chemin réel (après résolution des liens symboliques).
    pub binary: PathBuf,
    pub package: PackageInfo,
}

/// États de détection obligatoires. Les noms sont stables et exposés au protocole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LutrisState {
    NotInstalled,
    UnsupportedInstallType { kind: InstallKind },
    UnsupportedPackage { name: String },
    UnvalidatedVersion { version: String },
    DatabaseMissing,
    DatabaseLocked,
    SchemaUnknown { missing: Vec<String> },
    Available(LutrisInstall),
}

impl LutrisState {
    /// Nom stable de l'état, tel que présenté dans le protocole.
    pub fn name(&self) -> &'static str {
        match self {
            LutrisState::NotInstalled => "NotInstalled",
            LutrisState::UnsupportedInstallType { .. } => "UnsupportedInstallType",
            LutrisState::UnsupportedPackage { .. } => "UnsupportedPackage",
            LutrisState::UnvalidatedVersion { .. } => "UnvalidatedVersion",
            LutrisState::DatabaseMissing => "DatabaseMissing",
            LutrisState::DatabaseLocked => "DatabaseLocked",
            LutrisState::SchemaUnknown { .. } => "SchemaUnknown",
            LutrisState::Available(_) => "Available",
        }
    }
}

/// Résultat complet de la détection. Les champs connus sont renseignés même si l'état est un refus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectionReport {
    pub state: LutrisState,
    /// Identifiant `ID` de `/etc/os-release`, validé (caractères sûrs, 32 au plus).
    pub distribution_id: Option<String>,
    /// Chemin réel de l'exécutable, dès qu'il est trouvé.
    pub binary_path: Option<PathBuf>,
}

impl Distro {
    /// Gestionnaire de paquets de la distribution. Seul le gestionnaire du paquet officiel est consulté.
    pub fn package_manager(self) -> PackageManager {
        match self {
            Distro::Debian | Distro::Ubuntu => PackageManager::Dpkg,
            Distro::Arch => PackageManager::Pacman,
            Distro::Fedora => PackageManager::Rpm,
        }
    }
}
