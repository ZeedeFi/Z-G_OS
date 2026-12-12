//! Exécution de commandes de requête : sans shell, programme résolu dans des répertoires de confiance,
//! délai borné, sortie bornée sur stdout et stderr.

use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Taille maximale conservée pour CHAQUE flux (stdout et stderr).
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Répertoires système autorisés pour les programmes de requête. Le PATH de l'appelant n'est jamais lu.
pub const TRUSTED_DIRS: &[&str] = &["/usr/sbin", "/usr/bin", "/sbin", "/bin"];

/// PATH transmis au processus enfant : uniquement les répertoires de confiance.
const CHILD_PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    /// Code de retour. `-1` si le processus a été interrompu par un signal.
    pub status: i32,
    pub stdout: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// Programme introuvable dans les répertoires de confiance : le gestionnaire est absent.
    NotFound,
    /// Programme trouvé mais non fiable : propriétaire, permissions ou lien hors répertoire de confiance.
    UntrustedExecutable(String),
    Timeout,
    /// stdout ou stderr dépasse `MAX_OUTPUT_BYTES`.
    OutputTooLarge,
    Io(String),
}

pub trait CommandRunner: Send + Sync {
    /// Exécute `program` avec `args` (sans shell). Renvoie une erreur si le programme est absent, non fiable,
    /// ou si `timeout` est dépassé.
    fn run(
        &self,
        program: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutput, RunError>;
}

/// Exécution réelle, limitée aux répertoires système de confiance.
pub struct SystemRunner;

impl CommandRunner for SystemRunner {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutput, RunError> {
        let dirs: Vec<PathBuf> = TRUSTED_DIRS.iter().map(PathBuf::from).collect();
        run_in(&dirs, program, args, timeout)
    }
}

/// Résout `program` dans `dirs`, dans l'ordre. Seul le premier fichier de ce nom est considéré :
/// s'il est non fiable, la résolution échoue au lieu de chercher ailleurs.
pub fn resolve_program(dirs: &[PathBuf], program: &str) -> Result<PathBuf, RunError> {
    if program.is_empty() || program.contains('/') || program.contains('\0') {
        return Err(RunError::NotFound);
    }
    let canonical_dirs: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| fs::canonicalize(d).ok())
        .collect();
    for dir in dirs {
        let candidate = dir.join(program);
        if fs::symlink_metadata(&candidate).is_err() {
            continue;
        }
        return check_trusted(&candidate, &canonical_dirs).map(|()| candidate);
    }
    Err(RunError::NotFound)
}

fn untrusted(reason: &str, path: &Path) -> RunError {
    RunError::UntrustedExecutable(format!("{reason} : {}", path.display()))
}

/// Vérifie qu'un exécutable est un fichier régulier, root-owned, non inscriptible par d'autres, dont le
/// chemin réel reste dans un répertoire de confiance et dont le répertoire n'est pas inscriptible par d'autres.
fn check_trusted(candidate: &Path, canonical_dirs: &[PathBuf]) -> Result<(), RunError> {
    let real = fs::canonicalize(candidate).map_err(|e| RunError::Io(e.to_string()))?;
    let real_dir = real
        .parent()
        .ok_or_else(|| untrusted("chemin sans répertoire", candidate))?;
    if !canonical_dirs.iter().any(|d| d == real_dir) {
        return Err(untrusted("lien vers un répertoire non fiable", candidate));
    }
    let file_meta = fs::metadata(&real).map_err(|e| RunError::Io(e.to_string()))?;
    if !file_meta.is_file() {
        return Err(untrusted("cible non régulière", candidate));
    }
    if file_meta.mode() & 0o111 == 0 {
        return Err(untrusted("non exécutable", candidate));
    }
    if file_meta.uid() != 0 {
        return Err(untrusted("propriétaire différent de root", candidate));
    }
    if file_meta.permissions().mode() & 0o022 != 0 {
        return Err(untrusted(
            "fichier inscriptible par le groupe ou les autres",
            candidate,
        ));
    }
    let dir_meta = fs::metadata(real_dir).map_err(|e| RunError::Io(e.to_string()))?;
    if dir_meta.permissions().mode() & 0o022 != 0 {
        return Err(untrusted(
            "répertoire inscriptible par le groupe ou les autres",
            real_dir,
        ));
    }
    Ok(())
}

/// Exécution avec des répertoires de confiance explicites. Utilisée par `SystemRunner` et par les tests.
pub fn run_in(
    dirs: &[PathBuf],
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<CommandOutput, RunError> {
    let resolved = resolve_program(dirs, program)?;
    let mut child = Command::new(&resolved)
        .args(args)
        .env_clear()
        .env("PATH", CHILD_PATH)
        .env("LC_ALL", "C")
        .env("LANG", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => RunError::NotFound,
            _ => RunError::Io(e.to_string()),
        })?;

    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        return Err(RunError::Io("flux de sortie indisponibles".into()));
    };
    let out_handle = read_limited(out);
    let err_handle = read_limited(err);

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(RunError::Timeout);
                }
                thread::sleep(POLL_INTERVAL);
            }
            Err(e) => return Err(RunError::Io(e.to_string())),
        }
    };

    let stdout = join(out_handle)?;
    let stderr = join(err_handle)?;
    // Chaque flux est vérifié séparément : un dépassement sur stderr est aussi une erreur.
    if stdout.len() > MAX_OUTPUT_BYTES || stderr.len() > MAX_OUTPUT_BYTES {
        return Err(RunError::OutputTooLarge);
    }
    Ok(CommandOutput {
        status: status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
    })
}

/// Lit au plus `MAX_OUTPUT_BYTES + 1` octets (la mémoire reste bornée), puis vide le reste du flux
/// pour que le processus ne se bloque pas sur un tube plein.
fn read_limited<R: Read + Send + 'static>(
    mut reader: R,
) -> thread::JoinHandle<io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        (&mut reader)
            .take(MAX_OUTPUT_BYTES as u64 + 1)
            .read_to_end(&mut buf)?;
        io::copy(&mut reader, &mut io::sink())?;
        Ok(buf)
    })
}

fn join(handle: thread::JoinHandle<io::Result<Vec<u8>>>) -> Result<Vec<u8>, RunError> {
    match handle.join() {
        Ok(Ok(buf)) => Ok(buf),
        Ok(Err(e)) => Err(RunError::Io(e.to_string())),
        Err(_) => Err(RunError::Io("lecture de sortie interrompue".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn tmp(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("zos-runner-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    fn make_exe(dir: &Path, name: &str, mode: u32) -> PathBuf {
        let f = dir.join(name);
        fs::write(&f, b"#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(mode)).unwrap();
        f
    }

    #[test]
    fn noms_de_programme_invalides_refuses() {
        let dirs = vec![PathBuf::from("/usr/bin")];
        for name in ["", "../bin/true", "/bin/true", "a\0b"] {
            assert_eq!(
                resolve_program(&dirs, name),
                Err(RunError::NotFound),
                "{name:?}"
            );
        }
    }

    #[test]
    fn programme_absent_des_repertoires_de_confiance() {
        let d = tmp("absent");
        assert_eq!(
            resolve_program(&[d.clone()], "dpkg-query"),
            Err(RunError::NotFound)
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn executable_de_confiance_resolu() {
        // La règle exige un propriétaire root. Un fichier créé par l'utilisateur qui exécute les tests
        // n'est donc accepté que si ce processus est root : le test vérifie la règle dans les deux cas.
        let d = tmp("ok");
        let exe = make_exe(&d, "outil", 0o755);
        let owner = fs::metadata(&exe).unwrap().uid();
        let resolved = resolve_program(&[d.clone()], "outil");
        if owner == 0 {
            assert_eq!(resolved.unwrap(), exe);
        } else {
            assert!(
                matches!(resolved, Err(RunError::UntrustedExecutable(_))),
                "{resolved:?}"
            );
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn le_path_herite_n_est_pas_utilise() {
        // L'exécutable existe dans un répertoire qui n'est PAS de confiance : il ne doit jamais être lancé,
        // même si l'appelant le place dans son PATH.
        let trusted = tmp("trusted-empty");
        let untrusted = tmp("untrusted-with-tool");
        make_exe(&untrusted, "dpkg-query", 0o755);
        let r = run_in(
            &[trusted.clone()],
            "dpkg-query",
            &["-W"],
            Duration::from_secs(5),
        );
        assert_eq!(r, Err(RunError::NotFound));
        let _ = fs::remove_dir_all(&trusted);
        let _ = fs::remove_dir_all(&untrusted);
    }

    #[test]
    fn repertoire_inscriptible_par_d_autres_refuse() {
        let d = tmp("writable-dir");
        make_exe(&d, "outil", 0o755);
        fs::set_permissions(&d, fs::Permissions::from_mode(0o777)).unwrap();
        let r = resolve_program(&[d.clone()], "outil");
        assert!(matches!(r, Err(RunError::UntrustedExecutable(_))), "{r:?}");
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn fichier_inscriptible_par_d_autres_refuse() {
        let d = tmp("writable-file");
        make_exe(&d, "outil", 0o777);
        let r = resolve_program(&[d.clone()], "outil");
        assert!(matches!(r, Err(RunError::UntrustedExecutable(_))), "{r:?}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn lien_vers_un_repertoire_non_fiable_refuse() {
        let trusted = tmp("link-trusted");
        let evil = tmp("link-evil");
        let target = make_exe(&evil, "vrai", 0o755);
        fs::set_permissions(&evil, fs::Permissions::from_mode(0o777)).unwrap();
        symlink(&target, trusted.join("outil")).unwrap();
        let r = resolve_program(&[trusted.clone()], "outil");
        assert!(matches!(r, Err(RunError::UntrustedExecutable(_))), "{r:?}");
        fs::set_permissions(&evil, fs::Permissions::from_mode(0o755)).unwrap();
        let _ = fs::remove_dir_all(&trusted);
        let _ = fs::remove_dir_all(&evil);
    }

    #[test]
    fn fichier_non_executable_refuse() {
        let d = tmp("not-exec");
        make_exe(&d, "outil", 0o644);
        let r = resolve_program(&[d.clone()], "outil");
        assert!(matches!(r, Err(RunError::UntrustedExecutable(_))), "{r:?}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn premier_candidat_non_fiable_bloque_la_recherche() {
        // Un candidat non fiable dans le premier répertoire ne doit pas laisser passer le suivant.
        let first = tmp("first-bad");
        let second = tmp("second-good");
        make_exe(&first, "outil", 0o777);
        make_exe(&second, "outil", 0o755);
        let r = resolve_program(&[first.clone(), second.clone()], "outil");
        assert!(matches!(r, Err(RunError::UntrustedExecutable(_))), "{r:?}");
        let _ = fs::remove_dir_all(&first);
        let _ = fs::remove_dir_all(&second);
    }
}
