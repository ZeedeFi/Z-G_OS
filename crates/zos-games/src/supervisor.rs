//! Supervision des processus lancés : suivi du PID, détection de la fin, arrêt propre.
//!
//! Un seul thread de supervision par jeu lancé. Il possède le processus : il interroge `try_wait` à
//! intervalle court, et applique l'arrêt demandé par `stop` (SIGTERM, puis SIGKILL après un délai de
//! grâce). L'état est publié dans une zone partagée : `GameManager` et le protocole ACS ne font que
//! le lire.
//!
//! Aucune opération de fichier ni de bibliothèque n'est faite ici. Ce module ne dépend que de
//! `session::LaunchedProcess`.

use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::session::{LaunchedProcess, ProcessExit};

/// Délai entre SIGTERM et SIGKILL.
pub const DEFAULT_GRACE: Duration = Duration::from_secs(5);
/// Intervalle d'interrogation du processus.
pub const DEFAULT_POLL: Duration = Duration::from_millis(20);

/// État du processus d'un jeu. Indépendant de `GameState` : un jeu lancé n'est pas un nouvel état
/// de la bibliothèque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunPhase {
    /// Jamais lancé, ou lancé puis oublié (redémarrage du serveur).
    NotRunning,
    Running,
    /// Arrêt demandé, en attente de la fin du processus.
    Stopping,
    /// Processus terminé. `exit_code` et `stopped_by_request` disent comment.
    Exited,
    /// Le superviseur n'a pas pu suivre ou arrêter le processus. `message` donne la cause.
    Failed,
}

impl RunPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            RunPhase::NotRunning => "not_running",
            RunPhase::Running => "running",
            RunPhase::Stopping => "stopping",
            RunPhase::Exited => "exited",
            RunPhase::Failed => "failed",
        }
    }
}

/// Instantané de l'état d'un processus supervisé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunStatus {
    pub phase: RunPhase,
    pub pid: Option<u32>,
    /// Secondes Unix depuis le lancement.
    pub started_at: Option<u64>,
    /// Code de sortie. `None` si terminé par un signal ou pas encore terminé.
    pub exit_code: Option<i32>,
    /// Vrai si la fin fait suite à un arrêt demandé par Z-OS_API.
    pub stopped_by_request: bool,
    /// Cause d'un `Failed`.
    pub message: Option<String>,
}

impl RunStatus {
    pub fn not_running() -> Self {
        Self {
            phase: RunPhase::NotRunning,
            pid: None,
            started_at: None,
            exit_code: None,
            stopped_by_request: false,
            message: None,
        }
    }

    /// Fin normale et réussie : terminé de lui-même avec le code 0.
    pub fn is_success(&self) -> bool {
        self.phase == RunPhase::Exited && !self.stopped_by_request && self.exit_code == Some(0)
    }
}

/// Une seconde tentative de lancement pendant qu'un processus tourne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlreadyRunning;

struct Slot {
    status: Mutex<RunStatus>,
    changed: Condvar,
}

impl Slot {
    fn lock(&self) -> std::sync::MutexGuard<'_, RunStatus> {
        self.status.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// Registre des processus suivis, un par jeu. Aucun accès disque.
pub struct RunRegistry {
    slots: Mutex<BTreeMap<String, Arc<Slot>>>,
    grace: Duration,
    poll: Duration,
}

impl Default for RunRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl RunRegistry {
    pub fn new() -> Self {
        Self::with_timings(DEFAULT_GRACE, DEFAULT_POLL)
    }

    /// Délais réduits pour les tests.
    pub fn with_timings(grace: Duration, poll: Duration) -> Self {
        Self {
            slots: Mutex::new(BTreeMap::new()),
            grace,
            poll,
        }
    }

    /// Prend en charge un processus déjà lancé. Refusé si un processus tourne déjà pour ce jeu.
    pub fn start(
        &self,
        id: &str,
        process: Box<dyn LaunchedProcess>,
    ) -> Result<RunStatus, AlreadyRunning> {
        let mut slots = self.slots.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(existing) = slots.get(id) {
            let phase = existing.lock().phase;
            if matches!(phase, RunPhase::Running | RunPhase::Stopping) {
                return Err(AlreadyRunning);
            }
        }
        let status = RunStatus {
            phase: RunPhase::Running,
            pid: Some(process.pid()),
            started_at: Some(now_secs()),
            exit_code: None,
            stopped_by_request: false,
            message: None,
        };
        let slot = Arc::new(Slot {
            status: Mutex::new(status.clone()),
            changed: Condvar::new(),
        });
        slots.insert(id.to_owned(), slot.clone());
        drop(slots);
        let (grace, poll) = (self.grace, self.poll);
        thread::spawn(move || supervise(process, slot, grace, poll));
        Ok(status)
    }

    pub fn status(&self, id: &str) -> RunStatus {
        self.slot(id)
            .map(|s| s.lock().clone())
            .unwrap_or_else(RunStatus::not_running)
    }

    /// Vrai si un processus tourne ou s'arrête.
    pub fn is_active(&self, id: &str) -> bool {
        self.slot(id)
            .map(|s| matches!(s.lock().phase, RunPhase::Running | RunPhase::Stopping))
            .unwrap_or(false)
    }

    /// Demande l'arrêt propre, puis attend la fin au plus `wait`. Renvoie l'état atteint.
    ///
    /// Sans processus en cours, renvoie `NotRunning` : l'arrêt est idempotent.
    pub fn stop(&self, id: &str, wait: Duration) -> RunStatus {
        let Some(slot) = self.slot(id) else {
            return RunStatus::not_running();
        };
        let mut status = slot.lock();
        if status.phase != RunPhase::Running {
            return status.clone();
        }
        status.phase = RunPhase::Stopping;
        slot.changed.notify_all();
        let deadline = Instant::now() + wait;
        loop {
            if matches!(status.phase, RunPhase::Exited | RunPhase::Failed) {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let (guard, timeout) = slot
                .changed
                .wait_timeout(status, deadline - now)
                .unwrap_or_else(|p| p.into_inner());
            status = guard;
            if timeout.timed_out() {
                break;
            }
        }
        status.clone()
    }

    /// Libère la trace des processus terminés. Les processus actifs sont ignorés.
    pub fn forget_finished(&self) {
        let mut slots = self.slots.lock().unwrap_or_else(|p| p.into_inner());
        slots.retain(|_, s| matches!(s.lock().phase, RunPhase::Running | RunPhase::Stopping));
    }

    fn slot(&self, id: &str) -> Option<Arc<Slot>> {
        self.slots
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(id)
            .cloned()
    }
}

fn supervise(
    mut process: Box<dyn LaunchedProcess>,
    slot: Arc<Slot>,
    grace: Duration,
    poll: Duration,
) {
    let mut term_sent = false;
    let mut kill_sent = false;
    let mut deadline = Instant::now() + grace;
    loop {
        match process.try_wait() {
            Ok(Some(exit)) => return finish(&slot, exit),
            Ok(None) => {}
            Err(e) => return fail(&slot, format!("supervision impossible : {e}")),
        }

        let stopping = slot.lock().phase == RunPhase::Stopping;
        if stopping {
            if !term_sent {
                // Un échec de SIGTERM n'est pas fatal : SIGKILL suivra.
                let _ = process.terminate();
                term_sent = true;
                deadline = Instant::now() + grace;
            } else if !kill_sent && Instant::now() >= deadline {
                if process.kill().is_err() {
                    return fail(&slot, "arrêt impossible : SIGKILL refusé".into());
                }
                kill_sent = true;
                deadline = Instant::now() + grace;
            } else if kill_sent && Instant::now() >= deadline {
                return fail(&slot, "processus toujours actif après SIGKILL".into());
            }
        }
        thread::sleep(poll);
    }
}

fn finish(slot: &Slot, exit: ProcessExit) {
    let mut status = slot.lock();
    status.stopped_by_request = status.phase == RunPhase::Stopping;
    status.phase = RunPhase::Exited;
    status.exit_code = exit.code;
    status.message = None;
    slot.changed.notify_all();
}

fn fail(slot: &Slot, message: String) {
    let mut status = slot.lock();
    status.phase = RunPhase::Failed;
    status.message = Some(message);
    slot.changed.notify_all();
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};

    use crate::session::SystemProcess;

    const GRACE: Duration = Duration::from_millis(200);
    const POLL: Duration = Duration::from_millis(5);

    /// Doublure : le processus reste actif jusqu'à `terminate`, ou se termine seul.
    struct FakeProcess {
        pid: u32,
        alive: Arc<AtomicBool>,
        exit_code: Option<i32>,
        polls_before_exit: u32,
        polls: u32,
    }

    impl FakeProcess {
        fn running(pid: u32) -> (Self, Arc<AtomicBool>) {
            let alive = Arc::new(AtomicBool::new(true));
            (
                Self {
                    pid,
                    alive: alive.clone(),
                    exit_code: None,
                    polls_before_exit: u32::MAX,
                    polls: 0,
                },
                alive,
            )
        }

        fn ends_with(pid: u32, code: i32) -> Self {
            Self {
                pid,
                alive: Arc::new(AtomicBool::new(true)),
                exit_code: Some(code),
                polls_before_exit: 1,
                polls: 0,
            }
        }
    }

    impl LaunchedProcess for FakeProcess {
        fn pid(&self) -> u32 {
            self.pid
        }

        fn try_wait(&mut self) -> io::Result<Option<ProcessExit>> {
            if !self.alive.load(Ordering::SeqCst) {
                return Ok(Some(ProcessExit {
                    code: self.exit_code,
                }));
            }
            self.polls += 1;
            if self.polls >= self.polls_before_exit {
                self.alive.store(false, Ordering::SeqCst);
                return Ok(Some(ProcessExit {
                    code: self.exit_code,
                }));
            }
            Ok(None)
        }

        fn terminate(&mut self) -> io::Result<()> {
            self.alive.store(false, Ordering::SeqCst);
            Ok(())
        }

        fn kill(&mut self) -> io::Result<()> {
            self.alive.store(false, Ordering::SeqCst);
            Ok(())
        }
    }

    fn registry() -> RunRegistry {
        RunRegistry::with_timings(GRACE, POLL)
    }

    fn wait_until<F: Fn() -> bool>(f: F) -> bool {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if f() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(POLL);
        }
    }

    #[test]
    fn fin_normale_reussie() {
        let reg = registry();
        let status = reg
            .start("g", Box::new(FakeProcess::ends_with(4242, 0)))
            .unwrap();
        assert_eq!(status.phase, RunPhase::Running);
        assert_eq!(status.pid, Some(4242));
        assert!(status.started_at.unwrap() > 0);
        assert!(wait_until(|| reg.status("g").phase == RunPhase::Exited));
        let end = reg.status("g");
        assert_eq!(end.exit_code, Some(0));
        assert!(end.is_success());
        assert!(!end.stopped_by_request);
        assert!(!reg.is_active("g"));
    }

    #[test]
    fn fin_en_erreur_distinguée_du_succes() {
        let reg = registry();
        reg.start("g", Box::new(FakeProcess::ends_with(7, 3)))
            .unwrap();
        assert!(wait_until(|| reg.status("g").phase == RunPhase::Exited));
        let end = reg.status("g");
        assert_eq!(end.exit_code, Some(3));
        assert!(!end.is_success());
    }

    #[test]
    fn arret_propre_demande_et_attendu() {
        let reg = registry();
        let (p, _alive) = FakeProcess::running(10);
        reg.start("g", Box::new(p)).unwrap();
        let stopped = reg.stop("g", Duration::from_secs(1));
        assert_eq!(stopped.phase, RunPhase::Exited);
        assert!(stopped.stopped_by_request);
        assert!(
            !stopped.is_success(),
            "un arrêt demandé n'est pas une fin normale"
        );
    }

    #[test]
    fn arret_sans_processus_est_idempotent() {
        let reg = registry();
        assert_eq!(reg.status("inconnu"), RunStatus::not_running());
        assert_eq!(
            reg.stop("inconnu", Duration::from_millis(10)),
            RunStatus::not_running()
        );
    }

    #[test]
    fn deuxieme_lancement_refuse_pendant_execution() {
        let reg = registry();
        let (p, alive) = FakeProcess::running(11);
        reg.start("g", Box::new(p)).unwrap();
        let (second, _) = FakeProcess::running(12);
        assert_eq!(reg.start("g", Box::new(second)), Err(AlreadyRunning));
        assert!(reg.is_active("g"));
        let _ = reg.stop("g", Duration::from_secs(1));
        assert!(!alive.load(Ordering::SeqCst));
        // Après la fin, un nouveau lancement est accepté.
        assert!(reg
            .start("g", Box::new(FakeProcess::ends_with(13, 0)))
            .is_ok());
    }

    #[test]
    fn processus_reel_arrete_par_sigterm() {
        // Vérifie le chemin réel : SystemProcess, SIGTERM, attente de la fin.
        let reg = RunRegistry::with_timings(Duration::from_secs(2), POLL);
        let cmd = Command::new("/bin/sh");
        let mut cmd = cmd;
        cmd.arg("-c").arg("sleep 30");
        let process = SystemProcess::spawn(cmd).unwrap();
        let pid = process.pid();
        assert!(pid > 0);
        reg.start("reel", Box::new(process)).unwrap();
        assert!(reg.is_active("reel"));
        let stopped = reg.stop("reel", Duration::from_secs(3));
        assert_eq!(stopped.phase, RunPhase::Exited, "{:?}", stopped.message);
        assert!(stopped.stopped_by_request);
    }

    #[test]
    fn processus_reel_qui_se_termine_seul() {
        let reg = RunRegistry::with_timings(GRACE, POLL);
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c").arg("exit 0");
        reg.start("reel", Box::new(SystemProcess::spawn(cmd).unwrap()))
            .unwrap();
        assert!(wait_until(|| reg.status("reel").phase == RunPhase::Exited));
        let end = reg.status("reel");
        assert_eq!(end.exit_code, Some(0));
        assert!(end.is_success());
    }
}
