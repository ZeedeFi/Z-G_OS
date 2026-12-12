//! Tests du GameManager avec le backend natif sur de vrais dossiers temporaires (aucune donnée réelle touchée).

use std::fs;
use std::path::PathBuf;

use zos_games::{
    BackendError, Game, GameBackend, GameError, GameManager, GameState, NativeBackend,
};

/// Bouchon : un backend Lutris indisponible. Le vrai adaptateur vit dans `zos-modules`.
struct UnavailableLutris;

impl GameBackend for UnavailableLutris {
    fn name(&self) -> &'static str {
        "lutris"
    }
    fn available(&self) -> bool {
        false
    }
    fn location(&self, _game: &Game) -> Option<PathBuf> {
        None
    }
    fn prepare(&self, _game: &Game) -> Result<(), BackendError> {
        Err(BackendError::Unavailable("bouchon de test".into()))
    }
    fn verify(&self, _game: &Game) -> Result<bool, BackendError> {
        Err(BackendError::Unavailable("bouchon de test".into()))
    }
    fn uninstall(&self, _game: &Game) -> Result<(), BackendError> {
        Err(BackendError::Unavailable("bouchon de test".into()))
    }
}

struct Env {
    base: PathBuf,
}

impl Env {
    fn new(name: &str) -> Self {
        let mut base = std::env::temp_dir();
        base.push(format!("zos-games-it-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        Self { base }
    }

    fn library(&self) -> PathBuf {
        self.base.join("library.json")
    }

    fn games_root(&self) -> PathBuf {
        self.base.join("games")
    }

    fn manager(&self) -> GameManager {
        let backends: Vec<Box<dyn GameBackend>> = vec![
            Box::new(NativeBackend::new(self.games_root())),
            Box::new(UnavailableLutris),
        ];
        GameManager::open(self.library(), backends).unwrap()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

#[test]
fn cycle_complet_d_un_jeu_natif() {
    let env = Env::new("cycle");
    let m = env.manager();

    let g = m.add("celeste", "Celeste", "native", None).unwrap();
    assert_eq!(g.state, GameState::Registered);

    let (game, loc) = m.get("celeste").unwrap();
    assert_eq!(game.title, "Celeste");
    assert_eq!(loc, Some(env.games_root().join("celeste")));

    let p = m.prepare("celeste").unwrap();
    assert_eq!(p.state, GameState::Prepared);
    assert!(env.games_root().join("celeste").is_dir());

    let (installed, _) = m.verify("celeste").unwrap();
    assert!(!installed, "préparé mais contenu absent");

    fs::write(
        env.games_root().join("celeste").join("Celeste.bin"),
        b"data",
    )
    .unwrap();
    let (installed, g) = m.verify("celeste").unwrap();
    assert!(installed);
    assert_eq!(g.state, GameState::Installed);

    let u = m.uninstall("celeste").unwrap();
    assert_eq!(u.state, GameState::Registered);
    assert!(!env.games_root().join("celeste").exists());

    m.remove("celeste").unwrap();
    assert!(matches!(m.get("celeste"), Err(GameError::NotFound(_))));
}

#[test]
fn transitions_interdites_refusees() {
    let env = Env::new("transitions");
    let m = env.manager();
    m.add("doom", "Doom", "native", None).unwrap();

    // Vérifier un jeu enregistré est autorisé (lecture seule) : un jeu peut être installé par un
    // outil externe, comme Lutris. Le backend natif ne trouve aucun contenu ici.
    let (installed, g) = m.verify("doom").unwrap();
    assert!(!installed);
    assert_eq!(g.state, GameState::Registered);
    // On ne désinstalle pas un jeu enregistré.
    assert!(matches!(
        m.uninstall("doom"),
        Err(GameError::InvalidState {
            op: "uninstall",
            ..
        })
    ));

    m.prepare("doom").unwrap();
    // Pas de double préparation.
    assert!(matches!(
        m.prepare("doom"),
        Err(GameError::InvalidState { op: "prepare", .. })
    ));
    // On ne retire pas un jeu préparé de la bibliothèque.
    assert!(matches!(
        m.remove("doom"),
        Err(GameError::InvalidState { op: "remove", .. })
    ));
}

#[test]
fn installation_disparue_passe_en_echec() {
    let env = Env::new("vanished");
    let m = env.manager();
    m.add("hades", "Hades", "native", None).unwrap();
    m.prepare("hades").unwrap();
    fs::write(env.games_root().join("hades").join("h.bin"), b"x").unwrap();
    assert!(m.verify("hades").unwrap().0);

    fs::remove_file(env.games_root().join("hades").join("h.bin")).unwrap();
    let (installed, g) = m.verify("hades").unwrap();
    assert!(!installed);
    assert_eq!(g.state, GameState::Failed);
    assert_eq!(g.last_error.as_deref(), Some("contenu absent"));
    // Un jeu en échec peut être réparé : nouvelle préparation possible après désinstallation.
    m.uninstall("hades").unwrap();
    m.prepare("hades").unwrap();
}

#[test]
fn doublons_et_entrees_invalides() {
    let env = Env::new("invalid");
    let m = env.manager();
    m.add("ok-game", "Titre", "native", None).unwrap();
    assert!(matches!(
        m.add("ok-game", "Titre", "native", None),
        Err(GameError::Conflict(_))
    ));
    assert!(matches!(
        m.add("../evil", "T", "native", None),
        Err(GameError::InvalidId)
    ));
    assert!(matches!(
        m.add("bon", "", "native", None),
        Err(GameError::InvalidTitle)
    ));
    assert!(matches!(
        m.add("bon", "T", "steam", None),
        Err(GameError::UnknownBackend(_))
    ));
}

#[test]
fn lutris_non_implemente_et_signale() {
    let env = Env::new("lutris");
    let m = env.manager();
    m.add("ori", "Ori", "lutris", Some("ori-and-the-blind-forest"))
        .unwrap();
    // Le backend Lutris est indisponible dans cet environnement : préparation refusée proprement.
    let r = m.prepare("ori");
    assert!(matches!(r, Err(GameError::Backend(_))));
    let (g, loc) = m.get("ori").unwrap();
    assert_eq!(g.state, GameState::Failed);
    assert!(g.last_error.is_some());
    assert!(
        loc.is_none(),
        "emplacement géré par Lutris, inconnu de Z-OS_API"
    );
}

#[test]
fn persistance_entre_deux_ouvertures() {
    let env = Env::new("persist");
    {
        let m = env.manager();
        m.add("persist-me", "Persist", "native", Some("ref"))
            .unwrap();
        m.prepare("persist-me").unwrap();
    }
    let m2 = env.manager();
    let (g, _) = m2.get("persist-me").unwrap();
    assert_eq!(g.state, GameState::Prepared);
    assert_eq!(g.backend_ref.as_deref(), Some("ref"));
    assert_eq!(m2.list().len(), 1);
}

#[test]
fn le_backend_natif_ne_sort_jamais_de_sa_racine() {
    let env = Env::new("confine");
    let m = env.manager();
    // Un identifiant de jeu ne peut pas contenir de séparateur : la validation le refuse avant le backend.
    assert!(matches!(
        m.add("a/../../x", "T", "native", None),
        Err(GameError::InvalidId)
    ));
    assert!(!env.base.join("x").exists());
}

// ---------------------------------------------------------------------------------------------------
// Reproduction du problème 2 : la mémoire ne doit jamais diverger du disque quand l'écriture échoue.
// Pour provoquer l'échec, on supprime le répertoire de la bibliothèque : l'écriture atomique ne peut plus
// créer son fichier temporaire.
// ---------------------------------------------------------------------------------------------------

/// Rend l'écriture impossible sans effacer les données existantes : le répertoire est mis de côté et
/// remplacé par un fichier ordinaire, si bien que la création du fichier temporaire échoue.
fn break_persistence(env: &Env) {
    fs::rename(env.base.join("lib"), env.base.join("lib.aside")).unwrap();
    fs::write(env.base.join("lib"), b"bloque").unwrap();
}

fn restore_persistence(env: &Env) {
    fs::remove_file(env.base.join("lib")).unwrap();
    fs::rename(env.base.join("lib.aside"), env.base.join("lib")).unwrap();
}

fn lib_path_in_subdir(env: &Env) -> PathBuf {
    env.base.join("lib").join("library.json")
}

fn manager_at(env: &Env, path: PathBuf) -> GameManager {
    let backends: Vec<Box<dyn GameBackend>> = vec![Box::new(NativeBackend::new(env.games_root()))];
    GameManager::open(path, backends).unwrap()
}

#[test]
fn echec_persistance_add_ne_laisse_aucune_trace_en_memoire() {
    let env = Env::new("desync-add");
    fs::create_dir_all(env.base.join("lib")).unwrap();
    let m = manager_at(&env, lib_path_in_subdir(&env));
    break_persistence(&env);
    assert!(matches!(
        m.add("ghost", "Ghost", "native", None),
        Err(GameError::Storage(_))
    ));
    assert!(
        matches!(m.get("ghost"), Err(GameError::NotFound(_))),
        "un jeu non persisté ne doit pas exister en mémoire"
    );
}

#[test]
fn echec_persistance_prepare_garde_l_etat_precedent() {
    let env = Env::new("desync-prepare");
    fs::create_dir_all(env.base.join("lib")).unwrap();
    let m = manager_at(&env, lib_path_in_subdir(&env));
    m.add("hades", "Hades", "native", None).unwrap();
    break_persistence(&env);
    assert!(matches!(m.prepare("hades"), Err(GameError::Storage(_))));
    let (g, _) = m.get("hades").unwrap();
    assert_eq!(
        g.state,
        GameState::Registered,
        "état en mémoire = état persisté"
    );
}

#[test]
fn echec_persistance_verify_garde_l_etat_precedent() {
    let env = Env::new("desync-verify");
    fs::create_dir_all(env.base.join("lib")).unwrap();
    let m = manager_at(&env, lib_path_in_subdir(&env));
    m.add("doom", "Doom", "native", None).unwrap();
    m.prepare("doom").unwrap();
    fs::write(env.games_root().join("doom").join("d.bin"), b"x").unwrap();
    break_persistence(&env);
    assert!(matches!(m.verify("doom"), Err(GameError::Storage(_))));
    let (g, _) = m.get("doom").unwrap();
    assert_eq!(g.state, GameState::Prepared, "pas d'Installed non persisté");
}

#[test]
fn echec_persistance_uninstall_garde_l_etat_precedent() {
    let env = Env::new("desync-uninstall");
    fs::create_dir_all(env.base.join("lib")).unwrap();
    let m = manager_at(&env, lib_path_in_subdir(&env));
    m.add("nier", "Nier", "native", None).unwrap();
    m.prepare("nier").unwrap();
    fs::write(env.games_root().join("nier").join("n.bin"), b"x").unwrap();
    assert!(m.verify("nier").unwrap().0);
    break_persistence(&env);
    assert!(matches!(m.uninstall("nier"), Err(GameError::Storage(_))));
    let (g, _) = m.get("nier").unwrap();
    assert_eq!(
        g.state,
        GameState::Installed,
        "pas de Registered non persisté"
    );
}

#[test]
fn echec_persistance_remove_garde_le_jeu() {
    let env = Env::new("desync-remove");
    fs::create_dir_all(env.base.join("lib")).unwrap();
    let m = manager_at(&env, lib_path_in_subdir(&env));
    m.add("ori", "Ori", "native", None).unwrap();
    break_persistence(&env);
    assert!(matches!(m.remove("ori"), Err(GameError::Storage(_))));
    assert!(
        m.get("ori").is_ok(),
        "le jeu reste présent tant que la suppression n'est pas persistée"
    );
}

#[test]
fn apres_echec_memoire_et_disque_concordent() {
    let env = Env::new("desync-reopen");
    fs::create_dir_all(env.base.join("lib")).unwrap();
    let m = manager_at(&env, lib_path_in_subdir(&env));
    m.add("celeste", "Celeste", "native", None).unwrap();
    break_persistence(&env);
    let _ = m.prepare("celeste");
    restore_persistence(&env);
    let (in_memory, _) = m.get("celeste").unwrap();
    let reopened = manager_at(&env, lib_path_in_subdir(&env));
    let (on_disk, _) = reopened.get("celeste").unwrap();
    assert_eq!(in_memory, on_disk);
}
