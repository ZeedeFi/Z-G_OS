//! Fiabilité de GameManager : concurrence, pannes d'écriture, interruptions, migration v1 -> v2.
//!
//! Toutes les données vivent dans un répertoire temporaire propre à chaque test, supprimé à la sortie.

use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use zos_games::{
    BackendError, Game, GameBackend, GameError, GameManager, GameState, JsonStorage, Library,
    LibraryError, LibraryStorage, NativeBackend, Observed,
};

// ---------------------------------------------------------------------------------------------------
// Outils
// ---------------------------------------------------------------------------------------------------

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let mut p = std::env::temp_dir();
        p.push(format!("zos-fiab-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join("lib")).unwrap();
        fs::create_dir_all(p.join("games")).unwrap();
        Self(p)
    }
    fn lib_json(&self) -> PathBuf {
        self.0.join("lib").join("library.json")
    }
    fn games(&self) -> PathBuf {
        self.0.join("games")
    }
    fn game_dir(&self, id: &str) -> PathBuf {
        self.games().join(id)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Compteurs et comportements programmables d'un backend natif.
#[derive(Default)]
struct Hooks {
    prepare_calls: AtomicUsize,
    uninstall_calls: AtomicUsize,
    delay: Duration,
    fail_prepare: bool,
    fail_uninstall: bool,
    /// Panique juste après la création du dossier (interruption en pleine préparation).
    panic_after_prepare: bool,
    /// Panique avant toute suppression (interruption en désinstallation, rien n'a été fait).
    panic_before_remove: bool,
    /// Panique après la suppression (interruption en désinstallation, contenu déjà parti).
    panic_after_remove: bool,
    /// Une seule panique : utile pour vérifier que la réservation est libérée et que la suite fonctionne.
    panic_once: AtomicBool,
}

fn pause(d: Duration) {
    if !d.is_zero() {
        thread::sleep(d);
    }
}

/// Backend natif instrumenté. Il s'appelle « native » pour être substituable.
struct Hooked {
    inner: NativeBackend,
    hooks: Arc<Hooks>,
}

impl GameBackend for Hooked {
    fn name(&self) -> &'static str {
        "native"
    }
    fn available(&self) -> bool {
        true
    }
    fn location(&self, game: &Game) -> Option<PathBuf> {
        self.inner.location(game)
    }
    fn observe(&self, game: &Game) -> Result<Observed, BackendError> {
        self.inner.observe(game)
    }
    fn prepare(&self, game: &Game) -> Result<(), BackendError> {
        self.hooks.prepare_calls.fetch_add(1, Ordering::SeqCst);
        pause(self.hooks.delay);
        if self.hooks.fail_prepare {
            return Err(BackendError::Unavailable(
                "échec simulé de préparation".into(),
            ));
        }
        self.inner.prepare(game)?;
        if self.hooks.panic_after_prepare && self.hooks.panic_once.swap(false, Ordering::SeqCst) {
            panic!("interruption simulée après création du dossier");
        }
        Ok(())
    }
    fn verify(&self, game: &Game) -> Result<bool, BackendError> {
        pause(self.hooks.delay);
        self.inner.verify(game)
    }
    fn uninstall(&self, game: &Game) -> Result<(), BackendError> {
        self.hooks.uninstall_calls.fetch_add(1, Ordering::SeqCst);
        pause(self.hooks.delay);
        if self.hooks.panic_before_remove && self.hooks.panic_once.swap(false, Ordering::SeqCst) {
            panic!("interruption simulée avant suppression");
        }
        if self.hooks.fail_uninstall {
            return Err(BackendError::Unavailable(
                "échec simulé de désinstallation".into(),
            ));
        }
        let result = self.inner.uninstall(game);
        if self.hooks.panic_after_remove && self.hooks.panic_once.swap(false, Ordering::SeqCst) {
            panic!("interruption simulée après suppression");
        }
        result
    }
}

fn backend(dir: &Dir, hooks: Arc<Hooks>) -> Box<dyn GameBackend> {
    Box::new(Hooked {
        inner: NativeBackend::new(dir.games()),
        hooks,
    })
}

fn manager(dir: &Dir, hooks: Arc<Hooks>) -> GameManager {
    GameManager::open(dir.lib_json(), vec![backend(dir, hooks)]).unwrap()
}

/// Stockage qui échoue à des appels d'écriture précis (numérotés à partir de 1).
struct FaultyStorage {
    inner: JsonStorage,
    saves: AtomicUsize,
    fail_on: Vec<usize>,
}

impl LibraryStorage for FaultyStorage {
    fn load(&self) -> Result<Library, LibraryError> {
        self.inner.load()
    }
    fn save(&self, library: &Library) -> Result<(), LibraryError> {
        let n = self.saves.fetch_add(1, Ordering::SeqCst) + 1;
        if self.fail_on.contains(&n) {
            return Err(LibraryError::Io(std::io::Error::other(
                "panne d'écriture simulée",
            )));
        }
        self.inner.save(library)
    }
}

fn faulty(dir: &Dir, hooks: Arc<Hooks>, fail_on: Vec<usize>) -> GameManager {
    let storage = FaultyStorage {
        inner: JsonStorage::new(dir.lib_json()),
        saves: AtomicUsize::new(0),
        fail_on,
    };
    GameManager::with_storage(Box::new(storage), vec![backend(dir, hooks)]).unwrap()
}

/// Lit l'état tel qu'il est PERSISTÉ, sans passer par le gestionnaire.
fn persisted(dir: &Dir, id: &str) -> Game {
    let lib = JsonStorage::new(dir.lib_json()).load().unwrap();
    lib.get(id).cloned().expect("jeu persisté")
}

fn state_of(m: &GameManager, id: &str) -> GameState {
    m.get(id).unwrap().0.state
}

fn write_content(dir: &Dir, id: &str) {
    fs::write(dir.game_dir(id).join("contenu.bin"), b"donnees").unwrap();
}

fn is_busy(e: &GameError) -> bool {
    matches!(e, GameError::Busy(_))
}

// ---------------------------------------------------------------------------------------------------
// Concurrence
// ---------------------------------------------------------------------------------------------------

#[test]
fn lecture_immediate_pendant_une_operation_lente() {
    let d = Dir::new("c1");
    let hooks = Arc::new(Hooks {
        delay: Duration::from_millis(1000),
        ..Default::default()
    });
    let m = Arc::new(manager(&d, hooks));
    m.add("celeste", "Celeste", "native", None).unwrap();
    let m2 = m.clone();
    let t = thread::spawn(move || m2.prepare("celeste"));
    thread::sleep(Duration::from_millis(150));
    let start = Instant::now();
    let _ = m.list();
    let _ = m.get("celeste").unwrap();
    assert!(
        start.elapsed() < Duration::from_millis(300),
        "lecture bloquée : {:?}",
        start.elapsed()
    );
    t.join().unwrap().unwrap();
}

#[test]
fn deux_operations_sur_le_meme_jeu_une_seule_passe() {
    let d = Dir::new("c2");
    let hooks = Arc::new(Hooks {
        delay: Duration::from_millis(500),
        ..Default::default()
    });
    let m = Arc::new(manager(&d, hooks.clone()));
    m.add("hades", "Hades", "native", None).unwrap();
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let m = m.clone();
            thread::spawn(move || m.prepare("hades"))
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let ok = results.iter().filter(|r| r.is_ok()).count();
    let busy = results
        .iter()
        .filter(|r| matches!(r, Err(e) if is_busy(e)))
        .count();
    assert_eq!(ok, 1, "exactement une opération réussit");
    assert_eq!(busy, 1, "la seconde reçoit Busy");
    assert_eq!(
        hooks.prepare_calls.load(Ordering::SeqCst),
        1,
        "un seul appel backend"
    );
}

#[test]
fn operations_sur_des_jeux_differents_se_recouvrent() {
    let d = Dir::new("c3");
    let hooks = Arc::new(Hooks {
        delay: Duration::from_millis(500),
        ..Default::default()
    });
    let m = Arc::new(manager(&d, hooks));
    m.add("a-jeu", "A", "native", None).unwrap();
    m.add("b-jeu", "B", "native", None).unwrap();
    let start = Instant::now();
    let handles: Vec<_> = ["a-jeu", "b-jeu"]
        .into_iter()
        .map(|id| {
            let m = m.clone();
            thread::spawn(move || m.prepare(id))
        })
        .collect();
    for h in handles {
        h.join().unwrap().unwrap();
    }
    // Deux opérations de 500 ms : en série elles prendraient plus d'une seconde.
    assert!(
        start.elapsed() < Duration::from_millis(900),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn desinstallation_et_verification_concurrentes_refusent_la_seconde() {
    let d = Dir::new("c4");
    let hooks = Arc::new(Hooks {
        delay: Duration::from_millis(500),
        ..Default::default()
    });
    let m = Arc::new(manager(&d, hooks));
    m.add("nier", "Nier", "native", None).unwrap();
    m.prepare("nier").unwrap();
    write_content(&d, "nier");
    m.verify("nier").unwrap();
    let m1 = m.clone();
    let m2 = m.clone();
    let t1 = thread::spawn(move || m1.uninstall("nier").map(|_| ()));
    let t2 = thread::spawn(move || m2.verify("nier").map(|_| ()));
    let r1 = t1.join().unwrap();
    let r2 = t2.join().unwrap();
    let busy = [&r1, &r2]
        .iter()
        .filter(|r| matches!(r, Err(e) if is_busy(e)))
        .count();
    assert_eq!(
        busy, 1,
        "une seule des deux opérations passe : {r1:?} / {r2:?}"
    );
}

#[test]
fn panique_du_backend_libere_la_reservation() {
    let d = Dir::new("c5");
    let hooks = Arc::new(Hooks {
        panic_after_prepare: true,
        ..Default::default()
    });
    hooks.panic_once.store(true, Ordering::SeqCst);
    let m = manager(&d, hooks);
    m.add("ori", "Ori", "native", None).unwrap();
    let r = panic::catch_unwind(AssertUnwindSafe(|| m.prepare("ori")));
    assert!(r.is_err(), "le backend a paniqué");
    // La réservation a été libérée : la suite ne reçoit plus Busy, mais l'état réconcilié (Prepared).
    let next = m.prepare("ori");
    assert!(
        matches!(next, Err(GameError::InvalidState { .. })),
        "réservation libérée, état déjà préparé : {next:?}"
    );
    assert_eq!(state_of(&m, "ori"), GameState::Prepared);
}

// ---------------------------------------------------------------------------------------------------
// Pannes d'écriture
// ---------------------------------------------------------------------------------------------------

#[test]
fn echec_de_l_intention_prepare_n_appelle_pas_le_backend() {
    let d = Dir::new("p1");
    let hooks = Arc::new(Hooks::default());
    // Écriture n°1 = add, n°2 = intention de prepare.
    let m = faulty(&d, hooks.clone(), vec![2]);
    m.add("doom", "Doom", "native", None).unwrap();
    assert!(matches!(m.prepare("doom"), Err(GameError::Storage(_))));
    assert_eq!(hooks.prepare_calls.load(Ordering::SeqCst), 0);
    assert_eq!(state_of(&m, "doom"), GameState::Registered);
    assert!(!d.game_dir("doom").exists(), "aucun dossier créé");
}

#[test]
fn echec_du_resultat_prepare_laisse_un_etat_reconcilie_au_rechargement() {
    let d = Dir::new("p2");
    let hooks = Arc::new(Hooks::default());
    // add = 1, intention = 2, résultat = 3 (en échec).
    let m = faulty(&d, hooks.clone(), vec![3]);
    m.add("hades", "Hades", "native", None).unwrap();
    let r = m.prepare("hades");
    assert!(
        matches!(r, Err(GameError::StateUnsaved { op: "prepare", .. })),
        "{r:?}"
    );
    assert_eq!(hooks.prepare_calls.load(Ordering::SeqCst), 1);
    assert!(
        d.game_dir("hades").join(".zos-prepared").exists(),
        "le backend a bien agi"
    );
    // Mémoire = disque = état transitoire.
    assert_eq!(state_of(&m, "hades"), GameState::Preparing);
    assert_eq!(persisted(&d, "hades").state, GameState::Preparing);
    // Au rechargement, l'état réel (marqueur présent) redonne Prepared.
    let reopened = manager(&d, Arc::new(Hooks::default()));
    assert_eq!(state_of(&reopened, "hades"), GameState::Prepared);
    assert_eq!(persisted(&d, "hades").state, GameState::Prepared);
}

#[test]
fn echec_de_l_intention_uninstall_ne_supprime_rien() {
    let d = Dir::new("p3");
    let hooks = Arc::new(Hooks::default());
    // add=1, prepare intention=2, prepare résultat=3, verify=4, uninstall intention=5 (en échec).
    let m = faulty(&d, hooks.clone(), vec![5]);
    m.add("nier", "Nier", "native", None).unwrap();
    m.prepare("nier").unwrap();
    write_content(&d, "nier");
    assert!(m.verify("nier").unwrap().0);
    let r = m.uninstall("nier");
    assert!(matches!(r, Err(GameError::Storage(_))), "{r:?}");
    assert_eq!(
        hooks.uninstall_calls.load(Ordering::SeqCst),
        0,
        "backend non appelé"
    );
    assert!(
        d.game_dir("nier").join("contenu.bin").exists(),
        "contenu intact"
    );
    assert_eq!(state_of(&m, "nier"), GameState::Installed);
}

#[test]
fn echec_du_resultat_uninstall_apres_suppression_se_reconcilie() {
    let d = Dir::new("p4");
    let hooks = Arc::new(Hooks::default());
    // add=1, prepare=2,3, verify=4, uninstall intention=5, uninstall résultat=6 (en échec).
    let m = faulty(&d, hooks, vec![6]);
    m.add("nier", "Nier", "native", None).unwrap();
    m.prepare("nier").unwrap();
    write_content(&d, "nier");
    m.verify("nier").unwrap();
    let r = m.uninstall("nier");
    assert!(
        matches!(
            r,
            Err(GameError::StateUnsaved {
                op: "uninstall",
                ..
            })
        ),
        "{r:?}"
    );
    assert!(
        !d.game_dir("nier").exists(),
        "le contenu a bien été supprimé"
    );
    assert_eq!(
        state_of(&m, "nier"),
        GameState::Uninstalling,
        "mémoire = disque"
    );
    // Rechargement : l'état réel (aucun fichier) redonne Registered.
    let reopened = manager(&d, Arc::new(Hooks::default()));
    assert_eq!(state_of(&reopened, "nier"), GameState::Registered);
}

#[test]
fn echec_backend_et_persistance_conservent_les_deux_causes() {
    let d = Dir::new("p5");
    let hooks = Arc::new(Hooks {
        fail_prepare: true,
        ..Default::default()
    });
    // add=1, intention=2, état d'échec=3 (en échec).
    let m = faulty(&d, hooks, vec![3]);
    m.add("cave", "Cave", "native", None).unwrap();
    let err = m.prepare("cave").unwrap_err();
    let text = err.to_string();
    assert!(matches!(err, GameError::Combined { .. }), "{err:?}");
    assert!(
        text.contains("échec simulé de préparation"),
        "cause du backend conservée : {text}"
    );
    assert!(
        text.contains("panne d'écriture simulée"),
        "cause de persistance conservée : {text}"
    );
    // Disque : état transitoire ; aucun dossier créé par le backend.
    assert_eq!(persisted(&d, "cave").state, GameState::Preparing);
    let reopened = manager(&d, Arc::new(Hooks::default()));
    assert_eq!(state_of(&reopened, "cave"), GameState::Registered);
}

#[test]
fn echec_backend_seul_donne_failed_persiste() {
    let d = Dir::new("p5b");
    let hooks = Arc::new(Hooks {
        fail_uninstall: true,
        ..Default::default()
    });
    let m = manager(&d, hooks);
    m.add("cave", "Cave", "native", None).unwrap();
    m.prepare("cave").unwrap();
    let err = m.uninstall("cave").unwrap_err();
    assert!(matches!(err, GameError::Backend(_)), "{err:?}");
    assert_eq!(state_of(&m, "cave"), GameState::Failed);
    assert_eq!(persisted(&d, "cave").state, GameState::Failed);
}

#[test]
fn echec_de_persistance_de_verify_ne_change_pas_la_memoire() {
    let d = Dir::new("p6");
    let hooks = Arc::new(Hooks::default());
    // add=1, intention=2, résultat=3, verify=4 (en échec).
    let m = faulty(&d, hooks, vec![4]);
    m.add("nier", "Nier", "native", None).unwrap();
    m.prepare("nier").unwrap();
    write_content(&d, "nier");
    assert!(matches!(m.verify("nier"), Err(GameError::Storage(_))));
    assert_eq!(state_of(&m, "nier"), GameState::Prepared);
    let reopened = manager(&d, Arc::new(Hooks::default()));
    assert!(reopened.verify("nier").unwrap().0);
}

// ---------------------------------------------------------------------------------------------------
// Interruptions et récupération
// ---------------------------------------------------------------------------------------------------

#[test]
fn interruption_apres_suppression_se_reconcilie_en_registered() {
    let d = Dir::new("r1");
    let hooks = Arc::new(Hooks {
        panic_after_remove: true,
        ..Default::default()
    });
    hooks.panic_once.store(true, Ordering::SeqCst);
    let m = manager(&d, hooks);
    m.add("nier", "Nier", "native", None).unwrap();
    m.prepare("nier").unwrap();
    write_content(&d, "nier");
    m.verify("nier").unwrap();
    assert!(panic::catch_unwind(AssertUnwindSafe(|| m.uninstall("nier"))).is_err());
    // L'intention Uninstalling est sur disque, et le contenu est parti.
    assert_eq!(persisted(&d, "nier").state, GameState::Uninstalling);
    assert!(!d.game_dir("nier").exists());
    let reopened = manager(&d, Arc::new(Hooks::default()));
    assert_eq!(state_of(&reopened, "nier"), GameState::Registered);
}

#[test]
fn interruption_avant_suppression_garde_le_contenu() {
    let d = Dir::new("r2");
    let hooks = Arc::new(Hooks {
        panic_before_remove: true,
        ..Default::default()
    });
    hooks.panic_once.store(true, Ordering::SeqCst);
    let m = manager(&d, hooks);
    m.add("nier", "Nier", "native", None).unwrap();
    m.prepare("nier").unwrap();
    write_content(&d, "nier");
    m.verify("nier").unwrap();
    assert!(panic::catch_unwind(AssertUnwindSafe(|| m.uninstall("nier"))).is_err());
    let reopened = manager(&d, Arc::new(Hooks::default()));
    let (g, _) = reopened.get("nier").unwrap();
    assert_eq!(g.state, GameState::Failed);
    assert_eq!(
        g.last_error.as_deref(),
        Some(zos_games::manager::INTERRUPTED_UNINSTALL)
    );
    assert!(
        d.game_dir("nier").join("contenu.bin").exists(),
        "rien n'a été supprimé"
    );
}

#[test]
fn interruption_pendant_la_preparation_se_reconcilie_en_prepared() {
    let d = Dir::new("r3");
    let hooks = Arc::new(Hooks {
        panic_after_prepare: true,
        ..Default::default()
    });
    hooks.panic_once.store(true, Ordering::SeqCst);
    let m = manager(&d, hooks);
    m.add("hades", "Hades", "native", None).unwrap();
    assert!(panic::catch_unwind(AssertUnwindSafe(|| m.prepare("hades"))).is_err());
    assert_eq!(persisted(&d, "hades").state, GameState::Preparing);
    let reopened = manager(&d, Arc::new(Hooks::default()));
    assert_eq!(state_of(&reopened, "hades"), GameState::Prepared);
}

/// Backend sans observation : un état transitoire ne peut pas être résolu.
struct Blind;

impl GameBackend for Blind {
    fn name(&self) -> &'static str {
        "native"
    }
    fn available(&self) -> bool {
        true
    }
    fn location(&self, _g: &Game) -> Option<PathBuf> {
        None
    }
    fn prepare(&self, _g: &Game) -> Result<(), BackendError> {
        Ok(())
    }
    fn verify(&self, _g: &Game) -> Result<bool, BackendError> {
        Ok(false)
    }
    fn uninstall(&self, _g: &Game) -> Result<(), BackendError> {
        Ok(())
    }
}

#[test]
fn etat_transitoire_non_observable_devient_failed_sans_toucher_aux_fichiers() {
    let d = Dir::new("r4");
    let mut lib = Library::default();
    lib.put(Game {
        id: "incertain".into(),
        title: "Incertain".into(),
        backend: "native".into(),
        backend_ref: None,
        state: GameState::Uninstalling,
        last_error: None,
        revision: 3,
        stats: Default::default(),
    });
    fs::create_dir_all(d.game_dir("incertain")).unwrap();
    fs::write(d.game_dir("incertain").join("x.bin"), b"x").unwrap();
    JsonStorage::new(d.lib_json()).save(&lib).unwrap();

    let m = GameManager::open(d.lib_json(), vec![Box::new(Blind)]).unwrap();
    let (g, _) = m.get("incertain").unwrap();
    assert_eq!(g.state, GameState::Failed);
    assert!(g.last_error.unwrap().contains("état incertain"));
    assert!(
        d.game_dir("incertain").join("x.bin").exists(),
        "aucune suppression"
    );
    assert!(g.revision > 3, "révision incrémentée");
}

// ---------------------------------------------------------------------------------------------------
// Migration et format
// ---------------------------------------------------------------------------------------------------

const V1_FILE: &str = r#"{"version":1,"games":[
  {"id":"doom","title":"Doom","backend":"native","backend_ref":null,"state":"installed","last_error":null},
  {"id":"ori","title":"Ori","backend":"native","backend_ref":"x","state":"registered","last_error":null}
]}"#;

#[test]
fn migration_v1_vers_v2_conserve_les_etats() {
    let d = Dir::new("m1");
    fs::write(d.lib_json(), V1_FILE).unwrap();
    let m = manager(&d, Arc::new(Hooks::default()));
    let (doom, _) = m.get("doom").unwrap();
    assert_eq!(doom.state, GameState::Installed);
    assert_eq!(doom.revision, 0, "revision absente en v1 : 0");
    let (ori, _) = m.get("ori").unwrap();
    assert_eq!(ori.backend_ref.as_deref(), Some("x"));
}

#[test]
fn migration_v1_est_reecrite_en_v3_a_la_premiere_ouverture() {
    let d = Dir::new("m2");
    fs::write(d.lib_json(), V1_FILE).unwrap();
    let m = manager(&d, Arc::new(Hooks::default()));
    let text = fs::read_to_string(d.lib_json()).unwrap();
    assert!(text.contains("\"version\": 3"), "{text}");
    assert!(text.contains("\"revision\""));
    assert!(text.contains("\"kind\": \"z-games-library\""));
    assert!(text.contains("\"stats\""));
    // Les identifiants et les références sont conservés.
    let (ori, _) = m.get("ori").unwrap();
    assert_eq!(ori.backend_ref.as_deref(), Some("x"));
}

const V2_FILE: &str = r#"{"version":2,"games":[
  {"id":"celeste","title":"Celeste","backend":"lutris","backend_ref":"celeste-lutris",
   "state":"installed","last_error":null,"revision":7}
]}"#;

#[test]
fn migration_v2_vers_v3_conserve_le_jeu_et_ajoute_les_metadonnees() {
    let d = Dir::new("m5");
    fs::write(d.lib_json(), V2_FILE).unwrap();
    let m = manager(&d, Arc::new(Hooks::default()));
    let (g, _) = m.get("celeste").unwrap();
    assert_eq!(g.id, "celeste");
    assert_eq!(g.backend_ref.as_deref(), Some("celeste-lutris"));
    assert_eq!(g.revision, 7);
    assert_eq!(g.stats.playtime_secs, 0);
    assert_eq!(g.stats.last_launch_at, None);
    let text = fs::read_to_string(d.lib_json()).unwrap();
    assert!(text.contains("\"version\": 3"));
    let back = Library::load(&d.lib_json()).unwrap();
    assert_eq!(back.get("celeste").unwrap().revision, 7);
}

#[test]
fn migration_non_ecrite_si_le_disque_refuse_mais_memoire_migree() {
    let d = Dir::new("m7");
    fs::write(d.lib_json(), V2_FILE).unwrap();
    // La première écriture est celle de la migration : elle échoue ici.
    let m = faulty(&d, Arc::new(Hooks::default()), vec![1]);
    let (g, _) = m.get("celeste").unwrap();
    assert_eq!(g.stats.playtime_secs, 0, "modèle migré en mémoire");
    let text = fs::read_to_string(d.lib_json()).unwrap();
    assert!(
        text.contains("\"version\":2"),
        "fichier intact (v2 d'origine) : {text}"
    );
    // L'écriture suivante, réussie, écrit le format courant sans perte.
    m.add("nouveau", "Nouveau", "native", None).unwrap();
    let text = fs::read_to_string(d.lib_json()).unwrap();
    assert!(text.contains("\"version\": 3"), "{text}");
    let back = Library::load(&d.lib_json()).unwrap();
    assert_eq!(back.get("celeste").unwrap().revision, 7);
    assert!(back.contains("nouveau"));
}

#[test]
fn fichier_du_registre_acs_refuse() {
    let d = Dir::new("m6");
    let content = r#"{"kind":"acs-registry","version":3,"games":[]}"#;
    fs::write(d.lib_json(), content).unwrap();
    assert!(
        GameManager::open(d.lib_json(), vec![backend(&d, Arc::new(Hooks::default()))]).is_err()
    );
    assert_eq!(fs::read_to_string(d.lib_json()).unwrap(), content);
}

#[test]
fn version_inconnue_refusee_sans_reecriture() {
    let d = Dir::new("m3");
    let content = r#"{"version":4,"games":[]}"#;
    fs::write(d.lib_json(), content).unwrap();
    assert!(matches!(
        GameManager::open(d.lib_json(), vec![backend(&d, Arc::new(Hooks::default()))]),
        Err(GameError::Storage(_))
    ));
    assert_eq!(
        fs::read_to_string(d.lib_json()).unwrap(),
        content,
        "fichier intact"
    );
}

#[test]
fn fichier_corrompu_refuse_sans_reecriture() {
    let d = Dir::new("m4");
    let content = "{ corrompu";
    fs::write(d.lib_json(), content).unwrap();
    assert!(
        GameManager::open(d.lib_json(), vec![backend(&d, Arc::new(Hooks::default()))]).is_err()
    );
    assert_eq!(
        fs::read_to_string(d.lib_json()).unwrap(),
        content,
        "fichier intact"
    );
}

// ---------------------------------------------------------------------------------------------------
// Écriture atomique
// ---------------------------------------------------------------------------------------------------

#[test]
fn fichier_temporaire_residuel_est_remplace_sans_effet() {
    let d = Dir::new("a1");
    let m = manager(&d, Arc::new(Hooks::default()));
    // Résidu d'une écriture précédente interrompue : il ne doit ni bloquer ni corrompre la sauvegarde.
    fs::write(d.0.join("lib").join(".library.json.tmp"), b"residu").unwrap();
    m.add("ori", "Ori", "native", None).unwrap();
    assert!(!d.0.join("lib").join(".library.json.tmp").exists());
    assert!(JsonStorage::new(d.lib_json())
        .load()
        .unwrap()
        .contains("ori"));
}
