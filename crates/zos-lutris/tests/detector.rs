//! Scénarios de détection avec doublures : aucun Lutris réel, aucune commande réelle.

use std::path::PathBuf;

use zos_lutris::env::absolute_path_entries;
use zos_lutris::fakes::{FakeEnv, FakeRunner};
use zos_lutris::{InstallKind, LutrisDetector, LutrisState, PackageManager, RunError};

const DEBIAN_RELEASE: &str = "PRETTY_NAME=\"Debian\"\nID=debian\n";
const UBUNTU_RELEASE: &str = "NAME=\"Ubuntu\"\nID=ubuntu\n";
const ARCH_RELEASE: &str = "NAME=\"Arch Linux\"\nID=arch\n";
const FEDORA_RELEASE: &str = "NAME=\"Fedora Linux\"\nID=fedora\n";

const BIN: &str = "/usr/games/lutris";

/// Environnement : `/usr/bin` et `/usr/games` dans le PATH, plus le répertoire de l'exécutable simulé.
fn env_with(binary_at: &str, real: &str, os_release: Option<&str>) -> FakeEnv {
    let bin_dir = PathBuf::from(binary_at)
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut env = FakeEnv {
        path_dirs: vec![
            PathBuf::from("/usr/bin"),
            PathBuf::from("/usr/games"),
            bin_dir,
        ],
        os_release: os_release.map(str::to_owned),
        ..FakeEnv::default()
    };
    env.executables
        .insert(PathBuf::from(binary_at), PathBuf::from(real));
    env
}

fn detect(env: FakeEnv, runner: FakeRunner) -> (LutrisState, Option<String>) {
    let detector = LutrisDetector::new(Box::new(env), Box::new(runner));
    let r = detector.detect();
    (r.state, r.distribution_id)
}

fn detect_with_calls(env: FakeEnv, runner: FakeRunner) -> (LutrisState, Vec<String>) {
    // Le runner est partagé par référence pour lire ses appels après détection.
    let runner = std::sync::Arc::new(runner);
    struct Shared(std::sync::Arc<FakeRunner>);
    impl zos_lutris::CommandRunner for Shared {
        fn run(
            &self,
            p: &str,
            a: &[&str],
            t: std::time::Duration,
        ) -> Result<zos_lutris::CommandOutput, RunError> {
            self.0.run(p, a, t)
        }
    }
    let detector = LutrisDetector::new(Box::new(env), Box::new(Shared(runner.clone())));
    let state = detector.detect().state;
    (state, runner.calls())
}

const DPKG_OWNED: &str = "lutris: /usr/games/lutris\n";
const DPKG_INSTALLED: &str = "install ok installed 0.5.14-2\n";

fn debian_runner(version_line: &str) -> FakeRunner {
    FakeRunner::new()
        .respond("dpkg -S", 0, DPKG_OWNED)
        .respond("dpkg-query -W", 0, version_line)
}

#[test]
fn lutris_absent() {
    let env = FakeEnv {
        path_dirs: vec![PathBuf::from("/usr/bin")],
        os_release: Some(DEBIAN_RELEASE.into()),
        ..FakeEnv::default()
    };
    let (state, calls) = detect_with_calls(env, FakeRunner::new());
    assert_eq!(state, LutrisState::NotInstalled);
    assert!(calls.is_empty(), "aucune requête de paquet sans exécutable");
}

#[test]
fn lutris_trouve_hors_du_path_dans_usr_games() {
    // Ubuntu installe le binaire dans /usr/games. Ce répertoire manque au PATH d'un service
    // systemd : les chemins système fixes doivent le trouver quand même.
    let mut env = FakeEnv {
        path_dirs: vec![PathBuf::from("/usr/bin")],
        os_release: Some(UBUNTU_RELEASE.into()),
        ..FakeEnv::default()
    };
    env.executables
        .insert(PathBuf::from(BIN), PathBuf::from(BIN));
    let (state, _) = detect(env, debian_runner(DPKG_INSTALLED));
    let LutrisState::Available(install) = state else {
        panic!("Available attendu : {state:?}");
    };
    assert_eq!(install.binary, PathBuf::from(BIN));
    assert_eq!(install.package.manager, PackageManager::Dpkg);
}

#[test]
fn snap_trouve_hors_du_path_est_refuse() {
    // /snap/bin n'est pas toujours dans le PATH : l'installation Snap reste reconnue et refusée.
    let mut env = FakeEnv {
        path_dirs: vec![PathBuf::from("/usr/bin")],
        os_release: Some(UBUNTU_RELEASE.into()),
        ..FakeEnv::default()
    };
    env.executables.insert(
        PathBuf::from("/snap/bin/lutris"),
        PathBuf::from("/snap/bin/lutris"),
    );
    let (state, calls) = detect_with_calls(env, FakeRunner::new());
    assert_eq!(
        state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::Snap
        }
    );
    assert!(calls.is_empty(), "aucune requête de paquet pour Snap");
}

#[test]
fn paquet_officiel_debian_disponible() {
    let report = LutrisDetector::new(
        Box::new(env_with(BIN, BIN, Some(DEBIAN_RELEASE))),
        Box::new(debian_runner(DPKG_INSTALLED)),
    )
    .detect();
    let LutrisState::Available(install) = report.state else {
        panic!("Available attendu : {:?}", report.state);
    };
    assert_eq!(install.package.name, "lutris");
    assert_eq!(install.package.version, "0.5.14-2");
    assert_eq!(install.package.upstream, "0.5.14");
    assert_eq!(install.package.manager, PackageManager::Dpkg);
    assert_eq!(install.binary, PathBuf::from(BIN));
    assert_eq!(report.distribution_id.as_deref(), Some("debian"));
}

#[test]
fn paquet_officiel_ubuntu_disponible() {
    let report = LutrisDetector::new(
        Box::new(env_with(BIN, BIN, Some(UBUNTU_RELEASE))),
        Box::new(debian_runner("install ok installed 1:0.5.14-2ubuntu1\n")),
    )
    .detect();
    assert!(
        matches!(report.state, LutrisState::Available(_)),
        "{:?}",
        report.state
    );
    assert_eq!(report.distribution_id.as_deref(), Some("ubuntu"));
}

#[test]
fn paquet_officiel_arch_disponible_en_0_5_14() {
    let runner = FakeRunner::new().respond(
        "pacman -Qo",
        0,
        "/usr/bin/lutris is owned by lutris 0.5.14-1\n",
    );
    let (state, _) = detect(
        env_with("/usr/bin/lutris", "/usr/bin/lutris", Some(ARCH_RELEASE)),
        runner,
    );
    let LutrisState::Available(install) = state else {
        panic!("Available attendu : {state:?}");
    };
    assert_eq!(install.package.manager, PackageManager::Pacman);
    assert_eq!(install.package.upstream, "0.5.14");
}

#[test]
fn paquet_officiel_fedora_disponible_en_0_5_14() {
    let runner = FakeRunner::new().respond("rpm -qf", 0, "lutris\t0.5.14\t1.fc43\n");
    let (state, _) = detect(
        env_with("/usr/bin/lutris", "/usr/bin/lutris", Some(FEDORA_RELEASE)),
        runner,
    );
    let LutrisState::Available(install) = state else {
        panic!("Available attendu : {state:?}");
    };
    assert_eq!(install.package.manager, PackageManager::Rpm);
    assert_eq!(install.package.version, "0.5.14-1.fc43");
    assert_eq!(install.package.upstream, "0.5.14");
}

#[test]
fn version_0_5_23_acceptee_arch() {
    let runner = FakeRunner::new().respond(
        "pacman -Qo",
        0,
        "/usr/bin/lutris is owned by lutris 0.5.23-2\n",
    );
    let (state, _) = detect(
        env_with("/usr/bin/lutris", "/usr/bin/lutris", Some(ARCH_RELEASE)),
        runner,
    );
    let LutrisState::Available(install) = state else {
        panic!("Available attendu : {state:?}");
    };
    assert_eq!(install.package.upstream, "0.5.23");
    assert_eq!(install.package.version, "0.5.23-2");
    assert_eq!(install.package.manager, PackageManager::Pacman);
}

#[test]
fn version_0_5_23_acceptee_fedora() {
    let runner = FakeRunner::new().respond("rpm -qf", 0, "lutris\t0.5.23\t2.fc46\n");
    let (state, _) = detect(
        env_with("/usr/bin/lutris", "/usr/bin/lutris", Some(FEDORA_RELEASE)),
        runner,
    );
    let LutrisState::Available(install) = state else {
        panic!("Available attendu : {state:?}");
    };
    assert_eq!(install.package.upstream, "0.5.23");
}

#[test]
fn version_voisine_non_validee() {
    let runner = FakeRunner::new().respond(
        "pacman -Qo",
        0,
        "/usr/bin/lutris is owned by lutris 0.5.22-1\n",
    );
    let (state, _) = detect(
        env_with("/usr/bin/lutris", "/usr/bin/lutris", Some(ARCH_RELEASE)),
        runner,
    );
    assert_eq!(
        state,
        LutrisState::UnvalidatedVersion {
            version: "0.5.22-1".into()
        }
    );
}

#[test]
fn version_inconnue_ou_illisible() {
    let (state, _) = detect(
        env_with(BIN, BIN, Some(DEBIAN_RELEASE)),
        debian_runner("install ok installed 0.9.0-1\n"),
    );
    assert_eq!(
        state,
        LutrisState::UnvalidatedVersion {
            version: "0.9.0-1".into()
        }
    );

    let (state, _) = detect(
        env_with(BIN, BIN, Some(DEBIAN_RELEASE)),
        debian_runner("install ok installed xyz\n"),
    );
    assert!(
        matches!(state, LutrisState::UnvalidatedVersion { .. }),
        "{state:?}"
    );
}

#[test]
fn paquet_lutris_git_refuse() {
    let runner = FakeRunner::new().respond(
        "pacman -Qo",
        0,
        "/usr/bin/lutris is owned by lutris-git 0.5.17-1\n",
    );
    let (state, _) = detect(
        env_with("/usr/bin/lutris", "/usr/bin/lutris", Some(ARCH_RELEASE)),
        runner,
    );
    assert_eq!(
        state,
        LutrisState::UnsupportedPackage {
            name: "lutris-git".into()
        }
    );
}

#[test]
fn installation_flatpak_refusee_sans_requete() {
    let env = env_with(
        "/usr/bin/lutris",
        "/var/lib/flatpak/app/net.lutris.Lutris/current/active/export/bin/lutris",
        Some(DEBIAN_RELEASE),
    );
    let (state, calls) = detect_with_calls(env, FakeRunner::new());
    assert_eq!(
        state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::Flatpak
        }
    );
    assert!(calls.is_empty(), "aucune requête de paquet pour Flatpak");
}

#[test]
fn installation_flatpak_par_wrapper_refusee() {
    let env = env_with(
        "/home/u/.local/share/flatpak/exports/bin/lutris",
        "/home/u/.local/share/flatpak/exports/bin/lutris",
        Some(DEBIAN_RELEASE),
    );
    let (state, calls) = detect_with_calls(env, FakeRunner::new());
    assert_eq!(
        state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::Flatpak
        }
    );
    assert!(calls.is_empty());
}

#[test]
fn installation_snap_refusee_sans_requete() {
    let env = env_with(
        "/snap/bin/lutris",
        "/snap/lutris/current/bin/lutris",
        Some(DEBIAN_RELEASE),
    );
    let (state, calls) = detect_with_calls(env, FakeRunner::new());
    assert_eq!(
        state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::Snap
        }
    );
    assert!(calls.is_empty());
}

#[test]
fn executable_sans_proprietaire() {
    let runner =
        FakeRunner::new().respond("pacman -Qo", 1, "error: No package owns /usr/bin/lutris\n");
    let (state, _) = detect(
        env_with("/usr/bin/lutris", "/usr/bin/lutris", Some(ARCH_RELEASE)),
        runner,
    );
    assert_eq!(
        state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::Unowned
        }
    );
}

#[test]
fn paquet_supprime_compte_comme_non_possede() {
    let runner = debian_runner("deinstall ok config-files 0.5.14-2\n");
    let (state, _) = detect(env_with(BIN, BIN, Some(DEBIAN_RELEASE)), runner);
    assert_eq!(
        state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::Unowned
        }
    );
}

#[test]
fn gestionnaire_de_paquets_absent() {
    // Aucun programme `pacman` programmé : le runner renvoie NotFound.
    let (state, _) = detect(
        env_with("/usr/bin/lutris", "/usr/bin/lutris", Some(ARCH_RELEASE)),
        FakeRunner::new(),
    );
    assert_eq!(
        state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::ManagerUnavailable
        }
    );
}

#[test]
fn derive_ubuntu_accepte_par_id_like() {
    // Linux Mint ne fournit pas de paquet Lutris officiel : la détection est acceptée, puis la
    // requête code de retour répond `Unowned`.
    let report = LutrisDetector::new(
        Box::new(env_with(
            BIN,
            BIN,
            Some("NAME=\"Linux Mint\"\nID=linuxmint\nID_LIKE=ubuntu\n"),
        )),
        Box::new(FakeRunner::new().respond("dpkg -S", 0, DPKG_OWNED).respond(
            "dpkg-query -W",
            0,
            DPKG_INSTALLED,
        )),
    )
    .detect();
    let LutrisState::Available(install) = report.state else {
        panic!("Available attendu : {:?}", report.state);
    };
    assert_eq!(install.package.manager, PackageManager::Dpkg);
    // L'identifiant réel est conservé, pas celui de la famille.
    assert_eq!(report.distribution_id.as_deref(), Some("linuxmint"));
}

#[test]
fn derive_debian_accepte_par_id_like() {
    let (state, _) = detect(
        env_with(BIN, BIN, Some("NAME=\"Kali\"\nID=kali\nID_LIKE=debian\n")),
        debian_runner(DPKG_INSTALLED),
    );
    assert!(
        matches!(state, LutrisState::Available(_)),
        "Available attendu : {state:?}"
    );
}

#[test]
fn derive_arch_refuse_sans_requete() {
    // CachyOS : `ID=cachyos`, `ID_LIKE=arch`. Seul le paquet d'Arch a été vérifié.
    let env = env_with(
        BIN,
        BIN,
        Some("NAME=\"CachyOS\"\nID=cachyos\nID_LIKE=arch\n"),
    );
    let (state, calls) = detect_with_calls(env, FakeRunner::new());
    assert_eq!(
        state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::UnknownDistribution
        }
    );
    assert!(calls.is_empty());
}

#[test]
fn distribution_inconnue_refusee_sans_requete() {
    let env = env_with(BIN, BIN, Some("NAME=\"Inconnue\"\nID=inconnue\n"));
    let (state, calls) = detect_with_calls(env, FakeRunner::new());
    assert_eq!(
        state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::UnknownDistribution
        }
    );
    assert!(calls.is_empty());
}

#[test]
fn os_release_absent_donne_une_distribution_inconnue() {
    let env = env_with(BIN, BIN, None);
    let report = LutrisDetector::new(Box::new(env), Box::new(FakeRunner::new())).detect();
    assert_eq!(
        report.state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::UnknownDistribution
        }
    );
    assert_eq!(report.distribution_id, None);
}

#[test]
fn requete_en_depassement_de_delai_ou_sortie_inattendue() {
    let (state, _) = detect(
        env_with(BIN, BIN, Some(DEBIAN_RELEASE)),
        FakeRunner::new().fail("dpkg -S", RunError::Timeout),
    );
    assert_eq!(
        state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::QueryFailed
        }
    );

    let (state, _) = detect(
        env_with(BIN, BIN, Some(DEBIAN_RELEASE)),
        FakeRunner::new().respond("dpkg -S", 0, "bruit sans rapport\n"),
    );
    assert_eq!(
        state,
        LutrisState::UnsupportedInstallType {
            kind: InstallKind::QueryFailed
        }
    );
}

#[test]
fn seules_les_requetes_de_proprietaire_sont_executees() {
    let (_, calls) = detect_with_calls(
        env_with(BIN, BIN, Some(DEBIAN_RELEASE)),
        debian_runner(DPKG_INSTALLED),
    );
    assert_eq!(
        calls,
        vec!["dpkg -S".to_owned(), "dpkg-query -W".to_owned()]
    );
    assert!(
        calls.iter().all(|c| !c.starts_with("lutris")),
        "Lutris n'est jamais exécuté"
    );
}

#[test]
fn entrees_relatives_du_path_ignorees() {
    let entries = absolute_path_entries("/usr/bin:relatif:./local:/usr/games::/opt/bin");
    assert_eq!(
        entries,
        vec![
            PathBuf::from("/usr/bin"),
            PathBuf::from("/usr/games"),
            PathBuf::from("/opt/bin")
        ]
    );
}
