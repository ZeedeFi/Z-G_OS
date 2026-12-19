//! Configuration de la session graphique cible : Wayland uniquement, via Gamescope.
//!
//! Ce module ne touche jamais à la session hôte : `remove_var("DISPLAY")` ne modifie que
//! l'environnement du processus Z-G OS UI.

/// Exige `WAYLAND_DISPLAY` et retire `DISPLAY` du processus courant pour garantir qu'aucun
/// fallback X11 ne puisse être utilisé par `winit`.
pub fn ensure_wayland() -> Result<(), String> {
    let wayland = std::env::var("WAYLAND_DISPLAY")
        .map(|value| !value.is_empty())
        .unwrap_or(false);
    if !wayland {
        return Err(
            "WAYLAND_DISPLAY absent : Z-G OS UI doit être lancé dans Gamescope --expose-wayland"
                .to_owned(),
        );
    }
    std::env::remove_var("DISPLAY");
    Ok(())
}

/// Emplacement réservé au futur runtime Web/Chromium indépendant.
///
/// Aucune intégration n'est effectuée dans ce prototype : cette structure existe uniquement
/// pour matérialiser la frontière architecturale.
pub struct WebRuntimePlaceholder;

impl WebRuntimePlaceholder {
    pub const STATUS: &'static str = "non intégré dans le prototype";
}
