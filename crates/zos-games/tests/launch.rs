//! Cycle lancement -> supervision -> arrêt, avec un backend et un processus factices.
//! Aucun jeu réel n'est lancé.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use zos_games::{
    BackendError, Game, GameBackend, GameError, GameManager, GameState, LaunchedProcess,
    LibraryStorage, ProcessExit, RunPhase,
};

struct FakeProcess {
    alive: Arc<AtomicBool>,
    code: i32,
    polls: u32,
}

impl LaunchedProcess for FakeProcess {
    fn pid(&self) -> u32 {
        4242
    }

    fn try_wait(&mut self) -> io::Result<Option<ProcessExit>> {
        self.polls += 1;
        if !self.alive.load(Ordering::SeqCst) {
            return Ok(Some(ProcessExit {
                code: Some(self.code),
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

struct FakeBackend {
    launches: Arc<AtomicU32>,
    alive: Arc<AtomicBool>,
    verify: bool,
    launch_code: i32,
}

impl GameBackend for FakeBackend {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn available(&self) -> bool {
        true
    }

    fn location(&self, _game: &Game) -> Option<PathBuf> {
        None
    }

    fn prepare(&self, _game: &Game) -> Result<(), BackendError> {
        Ok(())
    }

    fn verify(&self, _game: &Game) -> Result<bool, BackendError> {
        Ok(self.verify)
    }

    fn uninstall(&self, _game: &Game) -> Result<(), BackendError> {
        Ok(())
    }

    fn launch(&self, _game: &Game) -> Result<Box<dyn LaunchedProcess>, BackendError> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeProcess {
            alive: self.alive.clone(),
            code: self.launch_code,
            polls: 0,
        }))
    }
}

fn temp_library(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("zos-launch-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_file(&p);
    p
}

/// Gestionnaire avec un jeu « installed » prêt à être lancé.
fn manager(name: &str) -> (GameManager, Arc<AtomicU32>, Arc<AtomicBool>) {
    let launches = Arc::new(AtomicU32::new(0));
    let alive = Arc::new(AtomicBool::new(true));
    let backend = FakeBackend {
        launches: launches.clone(),
        alive: alive.clone(),
        verify: true,
        launch_code: 0,
    };
    let m = GameManager::open(temp_library(name), vec![Box::new(backend)]).unwrap();
    m.add("celeste", "Celeste", "fake", None).unwrap();
    let (installed, _) = m.verify("celeste").unwrap();
    assert!(installed);
    (m, launches, alive)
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
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn cycle_complet_lancement_supervision_arret() {
    let (m, launches, _alive) = manager("cycle");
    assert_eq!(m.run_status("celeste").unwrap().phase, RunPhase::NotRunning);

    let started = m.launch("celeste").unwrap();
    assert_eq!(started.phase, RunPhase::Running);
    assert_eq!(started.pid, Some(4242));
    assert!(started.started_at.unwrap() > 0);
    assert_eq!(launches.load(Ordering::SeqCst), 1);
    // Le lancement ne change pas l'état de la bibliothèque.
    assert_eq!(m.get("celeste").unwrap().0.state, GameState::Installed);

    let running = m.run_status("celeste").unwrap();
    assert_eq!(running.phase, RunPhase::Running);

    let stopped = m.stop("celeste").unwrap();
    assert_eq!(stopped.phase, RunPhase::Exited);
    assert!(stopped.stopped_by_request);
    assert!(!stopped.is_success());
    assert_eq!(m.run_status("celeste").unwrap().phase, RunPhase::Exited);
    let _ = std::fs::remove_file(m.library_path());
}

#[test]
fn lancement_refuse_si_le_jeu_n_est_pas_installe() {
    let launches = Arc::new(AtomicU32::new(0));
    let backend = FakeBackend {
        launches: launches.clone(),
        alive: Arc::new(AtomicBool::new(true)),
        verify: false,
        launch_code: 0,
    };
    let m = GameManager::open(temp_library("non-installe"), vec![Box::new(backend)]).unwrap();
    m.add("x", "X", "fake", None).unwrap();
    let e = m.launch("x").unwrap_err();
    assert!(matches!(
        e,
        GameError::InvalidState {
            op: "launch",
            state: GameState::Registered
        }
    ));
    assert_eq!(launches.load(Ordering::SeqCst), 0, "backend jamais appelé");
    let _ = std::fs::remove_file(m.library_path());
}

#[test]
fn deuxieme_lancement_refuse_pendant_execution() {
    let (m, launches, _alive) = manager("busy");
    m.launch("celeste").unwrap();
    let e = m.launch("celeste").unwrap_err();
    assert!(matches!(e, GameError::Busy(_)), "{e:?}");
    assert_eq!(launches.load(Ordering::SeqCst), 1);
    m.stop("celeste").unwrap();
    let _ = std::fs::remove_file(m.library_path());
}

#[test]
fn fin_normale_reconnue_comme_succes() {
    let (m, _launches, alive) = manager("fin");
    m.launch("celeste").unwrap();
    // Le processus se termine de lui-même.
    alive.store(false, Ordering::SeqCst);
    assert!(wait_until(
        || m.run_status("celeste").unwrap().phase == RunPhase::Exited
    ));
    let end = m.run_status("celeste").unwrap();
    assert_eq!(end.exit_code, Some(0));
    assert!(end.is_success());
    assert!(!end.stopped_by_request);
    let _ = std::fs::remove_file(m.library_path());
}

#[test]
fn arret_et_etat_sur_jeu_inconnu() {
    let (m, _launches, _alive) = manager("inconnu");
    assert!(matches!(
        m.run_status("absent").unwrap_err(),
        GameError::NotFound(_)
    ));
    assert!(matches!(
        m.stop("absent").unwrap_err(),
        GameError::NotFound(_)
    ));
    assert!(matches!(
        m.launch("absent").unwrap_err(),
        GameError::NotFound(_)
    ));
    let _ = std::fs::remove_file(m.library_path());
}

#[test]
fn lancement_et_fin_comptabilises_une_seule_fois() {
    let (m, _launches, alive) = manager("stats");
    let started = m.launch("celeste").unwrap();
    let (g, _) = m.get("celeste").unwrap();
    assert_eq!(g.stats.sessions, 1);
    assert_eq!(g.stats.last_launch_at, started.started_at);
    assert_eq!(g.stats.playtime_secs, 0);

    // Fin observée : la session est comptée, puis plus jamais pour ce lancement.
    alive.store(false, Ordering::SeqCst);
    assert!(wait_until(
        || m.run_status("celeste").unwrap().phase == RunPhase::Exited
    ));
    let (g1, _) = m.get("celeste").unwrap();
    assert_eq!(g1.stats.sessions, 1);
    assert!(g1.stats.last_end_at.is_some());
    assert_eq!(g1.stats.last_exit_code, Some(0));

    let _ = m.run_status("celeste").unwrap();
    let (g2, _) = m.get("celeste").unwrap();
    assert_eq!(g2.stats.playtime_secs, g1.stats.playtime_secs);
    assert_eq!(g2.stats.last_end_at, g1.stats.last_end_at);

    // Les métadonnées sont durables : relues depuis le fichier.
    let lib = zos_games::JsonStorage::new(m.library_path().to_path_buf())
        .load()
        .unwrap();
    let saved = lib.get("celeste").unwrap();
    assert_eq!(saved.stats.sessions, 1);
    assert_eq!(saved.stats.last_launch_at, started.started_at);
    assert_eq!(saved.stats.last_exit_code, Some(0));
    let _ = std::fs::remove_file(m.library_path());
}

#[test]
fn arret_comptabilise_la_session() {
    let (m, _launches, _alive) = manager("stats-stop");
    m.launch("celeste").unwrap();
    let stopped = m.stop("celeste").unwrap();
    assert_eq!(stopped.phase, RunPhase::Exited);
    assert!(!stopped.is_success(), "arrêt demandé");
    let (g, _) = m.get("celeste").unwrap();
    assert_eq!(g.stats.sessions, 1);
    assert!(g.stats.last_end_at.is_some());
    assert_eq!(g.stats.last_exit_code, stopped.exit_code);
    let _ = std::fs::remove_file(m.library_path());
}

#[test]
fn arret_idempotent_sans_processus() {
    let (m, _launches, _alive) = manager("idempotent");
    let status = m.stop("celeste").unwrap();
    assert_eq!(status.phase, RunPhase::NotRunning);
    let _ = std::fs::remove_file(m.library_path());
}
