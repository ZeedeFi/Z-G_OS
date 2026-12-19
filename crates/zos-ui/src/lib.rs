//! Prototype d'interface Z-G OS conçu exclusivement pour Gamescope en mode imbriqué.
//!
//! Périmètre volontairement limité : navigation manette, actions A/B/Start, clavier virtuel
//! et écran d'accueil. Aucun appel à Lutris, à l'ACS ou aux autres modules métier.

pub mod actions;
pub mod app;
pub mod art;
pub mod audio;
pub mod console;
pub mod focus;
pub mod fonts;
pub mod icons;
pub mod input;
pub mod keyboard;
pub mod media;
pub mod model;
pub mod motion;
pub mod runtime;
pub mod screen;
pub mod shot;
pub mod theme;

pub use app::ZosApp;
pub use audio::{AudioEngine, RodioAudio, Sfx, SilentAudio};
pub use console::ConsoleScreen;
pub use input::{spawn_gamepad, InputMessage};
pub use model::{
    ConsoleState, DrawerConfig, GameEntry, Layer, LibraryFilter, MediaEntry, MediaImages,
    SettingsEntry, SettingsGroup, SettingsSection, Tab, GAMES, MEDIA, SETTINGS_SECTIONS,
};
pub use runtime::{ensure_wayland, WebRuntimePlaceholder};
pub use screen::HomeScreen;
