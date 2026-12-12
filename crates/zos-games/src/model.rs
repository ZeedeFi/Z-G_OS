//! Modèle du jeu et machine d'états. Aucune dépendance au protocole ni à un backend.
//!
//! Ce fichier décrit les données durables du registre de jeux de Z-G OS. Il ne faut pas le confondre
//! avec le registre des opérations ACS (`acs/registry.tsv`), qui décrit le protocole réseau.

use serde::{Deserialize, Serialize};

pub const MAX_ID_LEN: usize = 64;
pub const MAX_TITLE_LEN: usize = 128;
pub const MAX_BACKEND_LEN: usize = 16;
pub const MAX_REF_LEN: usize = 128;
pub const MAX_ERROR_LEN: usize = 1024;
/// Temps de jeu cumulé maximal accepté (100 ans, en secondes) : borne une valeur aberrante.
pub const MAX_PLAYTIME_SECS: u64 = 100 * 365 * 24 * 3600;

/// Identifiant de jeu : 1 à 64 caractères, minuscules ASCII, chiffres et tirets, sans tiret initial.
pub fn valid_game_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Titre : non vide, 128 caractères au plus, sans caractère de contrôle.
pub fn valid_title(title: &str) -> bool {
    let n = title.chars().count();
    n > 0 && n <= MAX_TITLE_LEN && !title.chars().any(char::is_control)
}

/// Nom de backend : 1 à 16 caractères, minuscules ASCII, chiffres et tirets (« native », « lutris »).
pub fn valid_backend(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_BACKEND_LEN
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Référence propre à un backend (par exemple le slug Lutris) : 1 à 128 caractères, sans caractère
/// de contrôle. La casse et les espaces internes sont conservés : Lutris utilise des slugs en minuscules,
/// mais Z-G OS ne l'impose pas.
pub fn valid_backend_ref(reference: &str) -> bool {
    let n = reference.chars().count();
    n > 0 && n <= MAX_REF_LEN && !reference.chars().any(char::is_control)
}

/// État d'un jeu dans la bibliothèque.
///
/// - `Registered` : enregistré, rien d'installé.
/// - `Preparing` : intention persistée avant la préparation (état transitoire).
/// - `Prepared` : emplacement préparé, contenu attendu.
/// - `Uninstalling` : intention persistée avant la désinstallation (état transitoire).
/// - `Installed` : contenu vérifié par le backend.
/// - `Failed` : dernière opération en échec ; le message est dans `Game::last_error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameState {
    Registered,
    Preparing,
    Prepared,
    Uninstalling,
    Installed,
    Failed,
}

impl GameState {
    pub fn as_str(self) -> &'static str {
        match self {
            GameState::Registered => "registered",
            GameState::Preparing => "preparing",
            GameState::Prepared => "prepared",
            GameState::Uninstalling => "uninstalling",
            GameState::Installed => "installed",
            GameState::Failed => "failed",
        }
    }

    /// Vrai pour un état persisté avant un appel backend. Il ne doit jamais rester sans réconciliation.
    pub fn is_transient(self) -> bool {
        matches!(self, GameState::Preparing | GameState::Uninstalling)
    }

    /// Préparer : depuis `Registered` ou `Failed`.
    pub fn can_prepare(self) -> bool {
        matches!(self, GameState::Registered | GameState::Failed)
    }

    /// Vérifier : depuis `Registered`, `Prepared` ou `Installed`. Depuis `Registered`, cela permet
    /// de reprendre un jeu installé par un outil externe (Lutris) sans passer par `prepare`.
    pub fn can_verify(self) -> bool {
        matches!(
            self,
            GameState::Registered | GameState::Prepared | GameState::Installed
        )
    }

    /// Désinstaller : depuis `Prepared`, `Installed` ou `Failed`. Retour à `Registered`.
    pub fn can_uninstall(self) -> bool {
        matches!(
            self,
            GameState::Prepared | GameState::Installed | GameState::Failed
        )
    }

    /// Retirer de la bibliothèque : seulement si rien n'est installé ni préparé.
    pub fn can_remove(self) -> bool {
        matches!(self, GameState::Registered | GameState::Failed)
    }
}

/// Métadonnées durables d'un jeu. Elles sont facultatives dans le fichier : un fichier v1 ou v2
/// n'en contient aucune et reçoit la valeur par défaut à la migration.
///
/// Toutes les dates sont des secondes Unix. `None` signifie « jamais mesuré » : aucune valeur n'est
/// inventée.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameStats {
    /// Temps de jeu cumulé, en secondes, sessions terminées seulement.
    #[serde(default)]
    pub playtime_secs: u64,
    /// Nombre de lancements comptabilisés.
    #[serde(default)]
    pub sessions: u64,
    /// Date du dernier lancement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_launch_at: Option<u64>,
    /// Date de la dernière fin de session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_end_at: Option<u64>,
    /// Code de sortie de la dernière session. `None` si le jeu a été arrêté par un signal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_exit_code: Option<i32>,
}

impl GameStats {
    /// Enregistre un lancement. Un seul appel par lancement.
    pub fn record_launch(&mut self, at: u64) {
        self.sessions = self.sessions.saturating_add(1);
        self.last_launch_at = Some(at);
    }

    /// Enregistre la fin d'une session. `played` est la durée mesurée par l'appelant.
    pub fn record_session(&mut self, played_secs: u64, ended_at: u64, exit_code: Option<i32>) {
        self.playtime_secs = self
            .playtime_secs
            .saturating_add(played_secs)
            .min(MAX_PLAYTIME_SECS);
        self.last_end_at = Some(ended_at);
        self.last_exit_code = exit_code;
    }

    /// Contrôle de cohérence. Aucune donnée n'est corrigée : une valeur incohérente est refusée.
    pub fn validate(&self) -> Result<(), String> {
        if self.playtime_secs > MAX_PLAYTIME_SECS {
            return Err(format!(
                "temps de jeu impossible : {} s",
                self.playtime_secs
            ));
        }
        if self.sessions == 0 && (self.playtime_secs > 0 || self.last_launch_at.is_some()) {
            return Err("session sans lancement enregistré".into());
        }
        if self.playtime_secs > 0 && self.last_launch_at.is_none() {
            return Err("temps de jeu sans date de lancement".into());
        }
        if let (Some(launch), Some(end)) = (self.last_launch_at, self.last_end_at) {
            if end < launch {
                return Err("fin de session antérieure au lancement".into());
            }
        } else if self.last_end_at.is_some() {
            return Err("fin de session sans lancement".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    pub id: String,
    pub title: String,
    /// Nom du backend qui gère ce jeu (ex. "native", "lutris").
    pub backend: String,
    /// Référence propre au backend (ex. slug Lutris), facultative.
    pub backend_ref: Option<String>,
    pub state: GameState,
    /// Dernier message d'erreur, effacé par une opération réussie.
    pub last_error: Option<String>,
    /// Compteur de modifications persistées. Absent dans le format v1 : valeur 0 à la migration.
    #[serde(default)]
    pub revision: u64,
    /// Métadonnées durables. Absentes dans les formats v1 et v2 : valeur par défaut à la migration.
    #[serde(default)]
    pub stats: GameStats,
}

impl Game {
    /// Valide toutes les données d'un jeu avant écriture ou après lecture.
    ///
    /// Les règles sont strictes : un fichier qui les viole est refusé et jamais réécrit. Les
    /// identifiants Z-G et les références de backend ne sont jamais transformés.
    pub fn validate(&self) -> Result<(), String> {
        if !valid_game_id(&self.id) {
            return Err(format!("identifiant de jeu invalide : {:?}", self.id));
        }
        if !valid_title(&self.title) {
            return Err(format!("titre invalide pour « {} »", self.id));
        }
        if !valid_backend(&self.backend) {
            return Err(format!("backend invalide pour « {} »", self.id));
        }
        if let Some(reference) = &self.backend_ref {
            if !valid_backend_ref(reference) {
                return Err(format!(
                    "référence de backend invalide pour « {} »",
                    self.id
                ));
            }
        }
        if let Some(error) = &self.last_error {
            if error.is_empty()
                || error.chars().count() > MAX_ERROR_LEN
                || error.chars().any(char::is_control)
            {
                return Err(format!("message d'erreur invalide pour « {} »", self.id));
            }
        }
        self.stats
            .validate()
            .map_err(|m| format!("{m} (jeu « {} »)", self.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str) -> Game {
        Game {
            id: id.into(),
            title: "Titre".into(),
            backend: "native".into(),
            backend_ref: None,
            state: GameState::Registered,
            last_error: None,
            revision: 0,
            stats: GameStats::default(),
        }
    }

    #[test]
    fn identifiants_de_jeu() {
        assert!(valid_game_id("doom-eternal"));
        assert!(valid_game_id("h2o2"));
        assert!(!valid_game_id(""));
        assert!(!valid_game_id("-debut"));
        assert!(!valid_game_id("Majuscule"));
        assert!(!valid_game_id("../etc"));
        assert!(!valid_game_id("a/b"));
        assert!(!valid_game_id(&"a".repeat(MAX_ID_LEN + 1)));
    }

    #[test]
    fn titres() {
        assert!(valid_title("Celeste"));
        assert!(!valid_title(""));
        assert!(!valid_title("a\nb"));
        assert!(!valid_title(&"x".repeat(MAX_TITLE_LEN + 1)));
    }

    #[test]
    fn noms_de_backend_et_references() {
        assert!(valid_backend("native"));
        assert!(valid_backend("lutris"));
        assert!(!valid_backend(""));
        assert!(!valid_backend("Steam"));
        assert!(!valid_backend("a/b"));
        assert!(!valid_backend(&"a".repeat(MAX_BACKEND_LEN + 1)));
        assert!(valid_backend_ref("ori-and-the-blind-forest"));
        assert!(valid_backend_ref("Référence avec espace"));
        assert!(!valid_backend_ref(""));
        assert!(!valid_backend_ref("a\nb"));
        assert!(!valid_backend_ref(&"a".repeat(MAX_REF_LEN + 1)));
    }

    #[test]
    fn transitions_autorisees() {
        use GameState::*;
        assert!(Registered.can_prepare() && Failed.can_prepare());
        assert!(!Prepared.can_prepare() && !Installed.can_prepare());
        assert!(Prepared.can_verify() && Installed.can_verify());
        assert!(Registered.can_verify(), "jeu installé par un outil externe");
        assert!(!Failed.can_verify());
        assert!(Prepared.can_uninstall() && Installed.can_uninstall() && Failed.can_uninstall());
        assert!(!Registered.can_uninstall());
        assert!(Registered.can_remove() && Failed.can_remove());
        assert!(!Installed.can_remove() && !Prepared.can_remove());
    }

    #[test]
    fn etats_transitoires_n_ouvrent_aucune_operation() {
        use GameState::*;
        for s in [Preparing, Uninstalling] {
            assert!(s.is_transient());
            assert!(!s.can_prepare() && !s.can_verify() && !s.can_uninstall() && !s.can_remove());
        }
        assert!(!Prepared.is_transient() && !Registered.is_transient());
    }

    #[test]
    fn noms_des_etats_stables() {
        assert_eq!(GameState::Preparing.as_str(), "preparing");
        assert_eq!(GameState::Uninstalling.as_str(), "uninstalling");
    }

    #[test]
    fn comptabilisation_des_sessions() {
        let mut s = GameStats::default();
        s.validate().unwrap();
        s.record_launch(1000);
        assert_eq!(s.sessions, 1);
        assert_eq!(s.last_launch_at, Some(1000));
        s.record_session(60, 1060, Some(0));
        assert_eq!(s.playtime_secs, 60);
        assert_eq!(s.last_end_at, Some(1060));
        assert_eq!(s.last_exit_code, Some(0));
        s.validate().unwrap();
        // Deux sessions s'additionnent.
        s.record_launch(2000);
        s.record_session(30, 2030, None);
        assert_eq!(s.playtime_secs, 90);
        assert_eq!(s.sessions, 2);
        assert_eq!(s.last_exit_code, None);
        s.validate().unwrap();
        // La borne évite un débordement.
        s.playtime_secs = MAX_PLAYTIME_SECS - 1;
        s.record_session(u64::MAX, 3000, Some(0));
        assert_eq!(s.playtime_secs, MAX_PLAYTIME_SECS);
    }

    #[test]
    fn incoherences_refusees() {
        let s = GameStats {
            playtime_secs: 10,
            ..Default::default()
        };
        assert!(s.validate().is_err(), "temps de jeu sans session");
        let s = GameStats {
            sessions: 1,
            last_launch_at: Some(100),
            last_end_at: Some(50),
            ..Default::default()
        };
        assert!(s.validate().is_err(), "fin avant le lancement");
        let s = GameStats {
            last_end_at: Some(50),
            ..Default::default()
        };
        assert!(s.validate().is_err(), "fin sans lancement");
        let s = GameStats {
            playtime_secs: MAX_PLAYTIME_SECS + 1,
            ..Default::default()
        };
        assert!(s.validate().is_err(), "temps de jeu impossible");
        let s = GameStats {
            sessions: 1,
            playtime_secs: 5,
            ..Default::default()
        };
        assert!(s.validate().is_err(), "temps de jeu sans date de lancement");
    }

    #[test]
    fn validation_complete_du_jeu() {
        let mut g = game("celeste");
        g.validate().unwrap();
        g.title = String::new();
        assert!(g.validate().is_err());
        let mut g = game("celeste");
        g.backend_ref = Some("a\nb".into());
        assert!(g.validate().is_err());
        let mut g = game("celeste");
        g.last_error = Some(String::new());
        assert!(g.validate().is_err());
        let mut g = game("celeste");
        g.stats.sessions = 1;
        g.stats.playtime_secs = 5;
        assert!(g.validate().is_err(), "session sans date de lancement");
    }
}
