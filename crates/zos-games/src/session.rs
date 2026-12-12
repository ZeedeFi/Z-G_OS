//! Processus lancé par un backend : interface minimale pour la supervision et l'arrêt.
//!
//! Un backend qui lance un jeu renvoie un `LaunchedProcess`. `GameManager` le confie au superviseur,
//! qui suit le processus jusqu'à sa fin. Aucun shell n'est utilisé : la commande est construite par le
//! backend avec des arguments séparés.

use std::io;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command};

use nix::sys::signal::{kill, Signal};
use nix::unistd::Pid;

/// Fin d'un processus. `code = None` signifie « terminé par un signal ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessExit {
    pub code: Option<i32>,
}

/// Processus suivi par `GameManager`.
///
/// `try_wait` ne bloque pas. `terminate` demande un arrêt propre (SIGTERM), `kill` force l'arrêt
/// (SIGKILL). L'implémentation réelle est `SystemProcess` ; les tests fournissent une doublure.
pub trait LaunchedProcess: Send {
    fn pid(&self) -> u32;
    fn try_wait(&mut self) -> io::Result<Option<ProcessExit>>;
    fn terminate(&mut self) -> io::Result<()>;
    fn kill(&mut self) -> io::Result<()>;
}

/// Processus enfant réel du système.
pub struct SystemProcess {
    child: Child,
    pid: u32,
}

impl SystemProcess {
    /// Lance `command` sans shell. stdin, stdout et stderr sont fermés : un processus qui écrit
    /// ne peut donc pas bloquer sur un tube plein.
    pub fn spawn(mut command: Command) -> io::Result<Self> {
        use std::process::Stdio;
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = command.spawn()?;
        let pid = child.id();
        Ok(Self { child, pid })
    }
}

fn signal(pid: u32, sig: Signal) -> io::Result<()> {
    match kill(Pid::from_raw(pid as i32), sig) {
        Ok(()) => Ok(()),
        // Le processus a déjà disparu : ce n'est pas une erreur pour l'appelant.
        Err(nix::errno::Errno::ESRCH) => Ok(()),
        Err(e) => Err(io::Error::other(e.to_string())),
    }
}

impl LaunchedProcess for SystemProcess {
    fn pid(&self) -> u32 {
        self.pid
    }

    fn try_wait(&mut self) -> io::Result<Option<ProcessExit>> {
        Ok(self.child.try_wait()?.map(|status| ProcessExit {
            code: status.code().or_else(|| status.signal().map(|_| 128)),
        }))
    }

    fn terminate(&mut self) -> io::Result<()> {
        signal(self.pid, Signal::SIGTERM)
    }

    fn kill(&mut self) -> io::Result<()> {
        // `Child::kill` couvre aussi le cas d'un enfant déjà terminé.
        self.child.kill()
    }
}
