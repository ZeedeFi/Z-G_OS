//! Interface commune des backends de gestion de jeux.
//!
//! Un backend décide comment un jeu est préparé, vérifié et désinstallé. `GameManager` ne connaît que
//! cette interface : ajouter un backend ne demande aucune modification du gestionnaire.

use std::fmt;
use std::io;
use std::path::PathBuf;

use crate::model::Game;
use crate::session::LaunchedProcess;

#[derive(Debug)]
pub enum BackendError {
    /// Fonction prévue mais pas encore validée sur un système réel.
    NotImplemented(&'static str),
    /// Le backend ou l'outil externe n'est pas disponible.
    Unavailable(String),
    /// Opération refusée pour des raisons de sécurité (ex. chemin hors de la racine).
    Refused(String),
    Io(io::Error),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BackendError::NotImplemented(what) => write!(f, "non implémenté : {what}"),
            BackendError::Unavailable(m) => write!(f, "backend indisponible : {m}"),
            BackendError::Refused(m) => write!(f, "opération refusée : {m}"),
            BackendError::Io(e) => write!(f, "erreur d'E/S : {e}"),
        }
    }
}

impl std::error::Error for BackendError {}

impl From<io::Error> for BackendError {
    fn from(e: io::Error) -> Self {
        BackendError::Io(e)
    }
}

/// État réel observé sur le disque. Lecture seule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Observed {
    /// Aucun emplacement pour ce jeu.
    Absent,
    /// Emplacement présent, sans contenu autre que le marqueur de préparation.
    MarkerOnly,
    /// Emplacement présent avec du contenu.
    Content,
}

pub trait GameBackend: Send + Sync {
    /// Nom stable du backend, utilisé dans la bibliothèque (ex. "native").
    fn name(&self) -> &'static str;

    /// Vrai si le backend peut agir maintenant (outil présent, racine accessible, etc.).
    fn available(&self) -> bool;

    /// Emplacement de stockage géré par ce backend, s'il est connu.
    fn location(&self, game: &Game) -> Option<PathBuf>;

    /// Observe l'état réel des fichiers, sans rien modifier. Par défaut : non observable.
    /// Un backend non observable laisse le gestionnaire marquer les états incertains comme `Failed`.
    fn observe(&self, _game: &Game) -> Result<Observed, BackendError> {
        Err(BackendError::NotImplemented("observation des fichiers"))
    }

    /// Prépare l'emplacement d'installation.
    fn prepare(&self, game: &Game) -> Result<(), BackendError>;

    /// Vrai si le contenu du jeu est présent et utilisable.
    fn verify(&self, game: &Game) -> Result<bool, BackendError>;

    /// Lance le jeu et renvoie le processus à superviser. Par défaut : non implémenté.
    ///
    /// Le backend construit la commande avec des arguments séparés, sans shell. La supervision
    /// (suivi du PID, arrêt) est assurée par `GameManager`.
    fn launch(&self, _game: &Game) -> Result<Box<dyn LaunchedProcess>, BackendError> {
        Err(BackendError::NotImplemented("lancement"))
    }

    /// Supprime le contenu installé par ce backend.
    fn uninstall(&self, game: &Game) -> Result<(), BackendError>;
}
