//! Propriétaire d'un fichier selon le gestionnaire de paquets. Chaque sortie est analysée
//! par des fonctions pures, testées sur des sorties de référence.

use std::path::Path;
use std::time::Duration;

use crate::runner::{CommandOutput, CommandRunner, RunError};
use crate::state::{PackageInfo, PackageManager};
use crate::version::upstream_from_debian_like;

pub const QUERY_TIMEOUT: Duration = Duration::from_secs(5);
const DPKG_INSTALLED_STATUS: &str = "install ok installed";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnerLookup {
    Owned(PackageInfo),
    NotOwned,
    ManagerUnavailable,
    QueryFailed(String),
}

/// Demande au gestionnaire de paquets quel paquet installé possède `binary`.
pub fn query_owner(
    runner: &dyn CommandRunner,
    manager: PackageManager,
    binary: &Path,
) -> OwnerLookup {
    let Some(path) = binary.to_str() else {
        return OwnerLookup::QueryFailed("chemin non UTF-8".into());
    };
    match manager {
        PackageManager::Dpkg => dpkg_owner(runner, path),
        PackageManager::Pacman => pacman_owner(runner, path),
        PackageManager::Rpm => rpm_owner(runner, path),
    }
}

fn run(
    runner: &dyn CommandRunner,
    program: &str,
    args: &[&str],
) -> Result<CommandOutput, OwnerLookup> {
    runner
        .run(program, args, QUERY_TIMEOUT)
        .map_err(|e| match e {
            RunError::NotFound => OwnerLookup::ManagerUnavailable,
            other => OwnerLookup::QueryFailed(format!("{program}: {other:?}")),
        })
}

fn dpkg_owner(runner: &dyn CommandRunner, path: &str) -> OwnerLookup {
    let out = match run(runner, "dpkg", &["-S", path]) {
        Ok(o) => o,
        Err(e) => return e,
    };
    match out.status {
        0 => {}
        1 => return OwnerLookup::NotOwned,
        s => return OwnerLookup::QueryFailed(format!("dpkg -S : code {s}")),
    }
    let Some(name) = parse_dpkg_owner(&out.stdout, path) else {
        return OwnerLookup::QueryFailed("sortie de dpkg -S inattendue".into());
    };

    let format = "-f=${Status} ${Version}\\n";
    let out = match run(runner, "dpkg-query", &["-W", format, &name]) {
        Ok(o) => o,
        Err(e) => return e,
    };
    match out.status {
        0 => {}
        1 => return OwnerLookup::NotOwned,
        s => return OwnerLookup::QueryFailed(format!("dpkg-query : code {s}")),
    }
    let Some((status, version)) = parse_dpkg_status(&out.stdout) else {
        return OwnerLookup::QueryFailed("sortie de dpkg-query inattendue".into());
    };
    if status != DPKG_INSTALLED_STATUS {
        // Paquet supprimé mais configuration conservée : le fichier n'appartient plus à un paquet installé.
        return OwnerLookup::NotOwned;
    }
    match upstream_from_debian_like(&version) {
        Some(upstream) => OwnerLookup::Owned(PackageInfo {
            manager: PackageManager::Dpkg,
            name,
            version,
            upstream,
        }),
        None => OwnerLookup::QueryFailed("version dpkg illisible".into()),
    }
}

fn pacman_owner(runner: &dyn CommandRunner, path: &str) -> OwnerLookup {
    let out = match run(runner, "pacman", &["-Qo", path]) {
        Ok(o) => o,
        Err(e) => return e,
    };
    match out.status {
        0 => {}
        1 => return OwnerLookup::NotOwned,
        s => return OwnerLookup::QueryFailed(format!("pacman -Qo : code {s}")),
    }
    let Some((name, version)) = parse_pacman_owner(&out.stdout) else {
        return OwnerLookup::QueryFailed("sortie de pacman -Qo inattendue".into());
    };
    match upstream_from_debian_like(&version) {
        Some(upstream) => OwnerLookup::Owned(PackageInfo {
            manager: PackageManager::Pacman,
            name,
            version,
            upstream,
        }),
        None => OwnerLookup::QueryFailed("version pacman illisible".into()),
    }
}

fn rpm_owner(runner: &dyn CommandRunner, path: &str) -> OwnerLookup {
    let qf = "%{NAME}\\t%{VERSION}\\t%{RELEASE}\\n";
    let out = match run(runner, "rpm", &["-qf", "--qf", qf, path]) {
        Ok(o) => o,
        Err(e) => return e,
    };
    match out.status {
        0 => {}
        1 => return OwnerLookup::NotOwned,
        s => return OwnerLookup::QueryFailed(format!("rpm -qf : code {s}")),
    }
    let Some((name, version, release)) = parse_rpm_owner(&out.stdout) else {
        return OwnerLookup::QueryFailed("sortie de rpm -qf inattendue".into());
    };
    OwnerLookup::Owned(PackageInfo {
        manager: PackageManager::Rpm,
        name,
        version: format!("{version}-{release}"),
        upstream: version,
    })
}

/// `dpkg -S` affiche `paquet[:architecture]: chemin`. Renvoie le nom sans l'architecture.
pub fn parse_dpkg_owner(stdout: &str, path: &str) -> Option<String> {
    stdout.lines().find_map(|line| {
        let (left, right) = line.split_once(": ")?;
        if right.trim() != path {
            return None;
        }
        let name = left.split(':').next()?.trim();
        // Nom de paquet Debian : minuscules, chiffres, '+', '-', '.' ; rejette les lignes de diversion.
        let valid = !name.is_empty()
            && name.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.')
            });
        valid.then(|| name.to_owned())
    })
}

/// `dpkg-query -f='${Status} ${Version}'` : le statut est formé de trois mots, suivi de la version.
pub fn parse_dpkg_status(stdout: &str) -> Option<(String, String)> {
    let line = stdout.lines().find(|l| !l.trim().is_empty())?;
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.len() < 4 {
        return None;
    }
    let version = words[words.len() - 1].to_owned();
    let status = words[..words.len() - 1].join(" ");
    Some((status, version))
}

/// `pacman -Qo` affiche `chemin is owned by NOM VERSION`.
pub fn parse_pacman_owner(stdout: &str) -> Option<(String, String)> {
    let line = stdout.lines().find(|l| l.contains("is owned by "))?;
    let rest = line.split_once("is owned by ")?.1;
    let words: Vec<&str> = rest.split_whitespace().collect();
    if words.len() != 2 {
        return None;
    }
    Some((words[0].to_owned(), words[1].to_owned()))
}

/// `rpm -qf --qf '%{NAME}\t%{VERSION}\t%{RELEASE}\n'` : une seule ligne attendue.
pub fn parse_rpm_owner(stdout: &str) -> Option<(String, String, String)> {
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() != 1 {
        return None;
    }
    let fields: Vec<&str> = lines[0].split('\t').collect();
    if fields.len() != 3 || fields.iter().any(|f| f.is_empty()) {
        return None;
    }
    Some((
        fields[0].to_owned(),
        fields[1].to_owned(),
        fields[2].to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpkg_owner_avec_et_sans_architecture() {
        assert_eq!(
            parse_dpkg_owner("lutris: /usr/games/lutris\n", "/usr/games/lutris").as_deref(),
            Some("lutris")
        );
        assert_eq!(
            parse_dpkg_owner("lutris:amd64: /usr/games/lutris\n", "/usr/games/lutris").as_deref(),
            Some("lutris")
        );
        // Une diversion ne doit pas être prise pour le propriétaire.
        assert_eq!(
            parse_dpkg_owner(
                "diversion by foo from: /usr/games/lutris\n",
                "/usr/games/lutris"
            ),
            None
        );
    }

    #[test]
    fn dpkg_statut() {
        assert_eq!(
            parse_dpkg_status("install ok installed 0.5.14-2\n"),
            Some(("install ok installed".into(), "0.5.14-2".into()))
        );
        assert_eq!(
            parse_dpkg_status("deinstall ok config-files 0.5.14-2\n")
                .unwrap()
                .0,
            "deinstall ok config-files"
        );
        assert_eq!(parse_dpkg_status(""), None);
    }

    #[test]
    fn pacman_proprietaire() {
        assert_eq!(
            parse_pacman_owner("/usr/bin/lutris is owned by lutris 0.5.23-2\n"),
            Some(("lutris".into(), "0.5.23-2".into()))
        );
        assert_eq!(
            parse_pacman_owner("error: No package owns /usr/bin/lutris\n"),
            None
        );
    }

    #[test]
    fn rpm_proprietaire() {
        assert_eq!(
            parse_rpm_owner("lutris\t0.5.14\t1.fc43\n"),
            Some(("lutris".into(), "0.5.14".into(), "1.fc43".into()))
        );
        assert_eq!(parse_rpm_owner("lutris\t0.5.14\n"), None);
        assert_eq!(parse_rpm_owner("a\t1\t2\nb\t1\t2\n"), None);
    }
}
