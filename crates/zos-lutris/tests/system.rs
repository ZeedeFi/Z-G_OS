//! Tests réels de l'exécuteur et de l'analyse dpkg, sur cette machine. Ils n'utilisent que des outils
//! de base (`echo`, `sleep`, `head`, `dpkg`) et ne touchent jamais à Lutris.

use std::path::Path;
use std::time::Duration;

use std::path::PathBuf;
use zos_lutris::owner::{query_owner, OwnerLookup};
use zos_lutris::runner::{resolve_program, MAX_OUTPUT_BYTES, TRUSTED_DIRS};
use zos_lutris::{CommandRunner, PackageManager, RunError, SystemRunner};

#[test]
fn execution_reelle_recupere_la_sortie() {
    let out = SystemRunner
        .run("echo", &["bonjour"], Duration::from_secs(5))
        .expect("echo disponible");
    assert_eq!(out.status, 0);
    assert_eq!(out.stdout, "bonjour\n");
}

#[test]
fn programme_absent_signale_notfound() {
    let r = SystemRunner.run("zos-programme-inexistant-42", &[], Duration::from_secs(5));
    assert_eq!(r, Err(RunError::NotFound));
}

#[test]
fn delai_depasse_tue_le_processus() {
    let start = std::time::Instant::now();
    let r = SystemRunner.run("sleep", &["10"], Duration::from_millis(200));
    assert_eq!(r, Err(RunError::Timeout));
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "le processus doit être interrompu"
    );
}

#[test]
fn sortie_trop_grande_refusee() {
    let arg = (MAX_OUTPUT_BYTES + 1).to_string();
    let r = SystemRunner.run("head", &["-c", &arg, "/dev/zero"], Duration::from_secs(5));
    assert_eq!(r, Err(RunError::OutputTooLarge));
}

#[test]
fn proprietaire_reel_dpkg() {
    if !Path::new("/usr/bin/dpkg").exists() {
        eprintln!("ignoré : /usr/bin/dpkg absent");
        return;
    }
    match query_owner(
        &SystemRunner,
        PackageManager::Dpkg,
        Path::new("/usr/bin/dpkg"),
    ) {
        OwnerLookup::Owned(p) => {
            assert_eq!(p.name, "dpkg");
            assert_eq!(p.manager, PackageManager::Dpkg);
            assert!(!p.upstream.is_empty());
        }
        other => panic!("paquet dpkg attendu, obtenu {other:?}"),
    }
}

#[test]
fn fichier_sans_proprietaire_reel() {
    if !Path::new("/usr/bin/dpkg").exists() {
        eprintln!("ignoré : /usr/bin/dpkg absent");
        return;
    }
    let r = query_owner(
        &SystemRunner,
        PackageManager::Dpkg,
        Path::new("/zos-chemin-inexistant/lutris"),
    );
    assert_eq!(r, OwnerLookup::NotOwned);
}

// --- Limites de sortie : stdout et stderr, séparément -----------------------------------------

#[test]
fn stdout_exactement_a_la_limite_accepte() {
    let arg = MAX_OUTPUT_BYTES.to_string();
    let out = SystemRunner
        .run("head", &["-c", &arg, "/dev/zero"], Duration::from_secs(5))
        .expect("stdout à la limite accepté");
    assert_eq!(out.stdout.len(), MAX_OUTPUT_BYTES);
}

#[test]
fn stdout_un_octet_au_dela_refuse() {
    let arg = (MAX_OUTPUT_BYTES + 1).to_string();
    let r = SystemRunner.run("head", &["-c", &arg, "/dev/zero"], Duration::from_secs(5));
    assert_eq!(r, Err(RunError::OutputTooLarge));
}

#[test]
fn stderr_trop_grand_refuse_meme_si_stdout_est_vide() {
    // dd écrit ses données sur stderr (via /dev/stderr) : seul le flux d'erreur dépasse la limite.
    let r = SystemRunner.run(
        "dd",
        &["if=/dev/zero", "of=/dev/stderr", "bs=70000", "count=1"],
        Duration::from_secs(5),
    );
    assert_eq!(r, Err(RunError::OutputTooLarge));
}

#[test]
fn stderr_petit_accepte() {
    let out = SystemRunner
        .run(
            "dd",
            &["if=/dev/zero", "of=/dev/null", "bs=1", "count=4"],
            Duration::from_secs(5),
        )
        .expect("stderr court accepté");
    assert_eq!(out.status, 0);
    assert!(out.stdout.is_empty());
}

#[test]
fn sortie_enorme_refusee_rapidement() {
    let start = std::time::Instant::now();
    let r = SystemRunner.run(
        "head",
        &["-c", "50000000", "/dev/zero"],
        Duration::from_secs(10),
    );
    assert_eq!(r, Err(RunError::OutputTooLarge));
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "lecture bornée, pas de mise en mémoire complète"
    );
}

// --- Résolution des commandes : répertoires de confiance -------------------------------------

#[test]
fn dpkg_query_resolu_dans_un_repertoire_de_confiance() {
    if !Path::new("/usr/bin/dpkg-query").exists() {
        eprintln!("ignoré : dpkg-query absent");
        return;
    }
    let dirs: Vec<PathBuf> = TRUSTED_DIRS.iter().map(PathBuf::from).collect();
    let resolved = resolve_program(&dirs, "dpkg-query").expect("dpkg-query de confiance");
    let canonical = std::fs::canonicalize(&resolved).unwrap();
    assert!(
        canonical.starts_with("/usr/bin")
            || canonical.starts_with("/usr/sbin")
            || canonical.starts_with("/bin")
            || canonical.starts_with("/sbin"),
        "{canonical:?}"
    );
}

#[test]
fn pacman_et_rpm_absents_signales_comme_gestionnaire_absent() {
    // Sur un système sans pacman ou rpm, la résolution doit renvoyer NotFound et non un chemin implicite.
    let dirs: Vec<PathBuf> = TRUSTED_DIRS.iter().map(PathBuf::from).collect();
    for program in ["pacman", "rpm"] {
        let present = dirs.iter().any(|d| d.join(program).exists());
        let r = resolve_program(&dirs, program);
        if present {
            assert!(r.is_ok(), "{program} présent mais non résolu : {r:?}");
        } else {
            assert_eq!(r, Err(RunError::NotFound), "{program}");
        }
    }
}
