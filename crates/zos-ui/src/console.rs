//! Écran console : adaptation fidèle de `z_g_os_console_interface_ps5_premium.html`.
//!
//! Toute la mise en page est peinte au `Painter` d'egui à partir des tokens CSS du concept
//! (barre supérieure, dock bas, carrousel glissant à tuiles carrées, bibliothèque, réglages
//! PS5 à deux colonnes, tiroir Lutris, centre de contrôle, lancement et cinématique d'ouverture).
//! Les animations restent événementielles : `request_repaint` seulement pendant une transition
//! ou, si les animations ambiantes sont actives, à 20 Hz.

use std::f32::consts::{PI, TAU};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind,
    Vec2,
};

use crate::actions::Action;
use crate::art;
use crate::audio::{AudioEngine, Sfx};
use crate::icons::{self, ControlGlyph, OptionGlyph, PsGlyph};
use crate::media::{self, MediaStore};
use crate::model::{
    ConsoleState, DrawerConfig, Layer, LibraryFilter, LibrarySort, MediaImages, SettingsEntry, Tab,
    GAMES, MEDIA, SETTINGS_SECTIONS,
};
use crate::motion::{ease_out_cubic, Tween};
use crate::theme;

const RUNNERS: &[&str] = &["wine-ge-8-26", "proton-experimental", "linux-native"];
const SETTINGS_HERO: &str = "setings heroes.png";
const SETTINGS_ART: crate::model::ArtStyle = crate::model::ArtStyle {
    c1: "#030811",
    c2: "#073b5b",
    c3: "#02060d",
    accent: "#1681b8",
    seed: 2.4,
};

/// Entrées du centre de contrôle minimaliste (barre d'icônes en bas de l'écran).
const CONTROL_ITEMS: [&str; 5] = [
    "Accueil",
    "Téléchargements",
    "Compte",
    "Son",
    "Alimentation",
];
const CC_HOME: usize = 0;
const CC_DOWNLOADS: usize = 1;
const CC_ACCOUNT: usize = 2;
const CC_SOUND: usize = 3;
const CC_POWER: usize = 4;
const CC_DURATION_SECS: f32 = 0.30;
/// Durée de l'écran « Fermeture du jeu ou de l'application… ».
const CLOSING_DURATION_SECS: f32 = 2.0;
/// Nombre de colonnes de la grille de la bibliothèque (comme la bibliothèque PS5).
const LIBRARY_COLS: usize = 5;

/// Entrée de la coque d'accueil après l'écran de démarrage : le carrousel arrive du bas-droite.
/// À l'arrivée, le message système « Logged in to Z OS » est affiché et l'audio de bienvenue
/// (2,5 s) est déjà terminé.
const WELCOME_ENTER_SECS: f32 = 1.45;
const WELCOME_LOGIN_TOAST: &str = "Logged in to Z OS";
/// Durée du fondu enchaîné entre deux héros (changement de jeu, d'app média ou d'onglet).
const HERO_CROSSFADE_SECS: f32 = 0.60;

fn clock_local() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY : `secs` et `tm` pointent vers des valeurs vivantes pendant l'appel.
    let ok = unsafe { !libc::localtime_r(&secs, &mut tm).is_null() };
    if ok {
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    } else {
        "--:--".to_owned()
    }
}

fn wall_secs() -> f32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f32())
        .unwrap_or(0.0)
}

fn edge_x(width: f32) -> f32 {
    (width * 0.036).clamp(28.0, 56.0)
}

fn edge_bottom(height: f32) -> f32 {
    (height * 0.03).clamp(22.0, 40.0)
}

fn text_size(painter: &Painter, text: &str, size: f32) -> Vec2 {
    painter
        .layout_no_wrap(text.to_owned(), FontId::proportional(size), Color32::WHITE)
        .size()
}

/// Mesure un texte dans une police précise (graisse comprise).
fn text_size_font(painter: &Painter, text: &str, font: FontId) -> Vec2 {
    painter
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size()
}

fn truncate_to_width(painter: &Painter, text: &str, size: f32, max_width: f32) -> String {
    truncate_to_width_font(painter, text, FontId::proportional(size), max_width)
}

fn truncate_to_width_font(painter: &Painter, text: &str, font: FontId, max_width: f32) -> String {
    if text_size_font(painter, text, font.clone()).x <= max_width {
        return text.to_owned();
    }
    let mut result: String = text.chars().collect();
    while result.chars().count() > 1 {
        result.pop();
        let candidate = format!("{}…", result.trim_end());
        if text_size_font(painter, &candidate, font.clone()).x <= max_width {
            return candidate;
        }
    }
    "…".to_owned()
}

fn carousel_scroll_target(virtual_index: isize) -> f32 {
    virtual_index as f32 - 1.0
}

fn next_carousel_index(current: usize, direction: isize, len: usize) -> usize {
    (current as isize + direction).rem_euclid(len as isize) as usize
}

fn flat_index(section: usize, group: usize, entry: usize) -> usize {
    let mut flat = 0;
    for (si, sec) in SETTINGS_SECTIONS.iter().enumerate() {
        for (gi, grp) in sec.groups.iter().enumerate() {
            for (ei, _) in grp.entries.iter().enumerate() {
                if si == section && gi == group && ei == entry {
                    return flat;
                }
                flat += 1;
            }
        }
    }
    flat
}

/// Points régulièrement espacés sur le périmètre d'un rectangle arrondi.
fn rounded_perimeter_points(rect: Rect, radius: f32, count: usize) -> Vec<Pos2> {
    #[derive(Clone, Copy)]
    enum Piece {
        Line(Pos2, Pos2, f32),
        Arc(Pos2, f32, f32, f32),
    }
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let (x0, y0, x1, y1) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let pieces = [
        Piece::Line(
            Pos2::new(x0 + r, y0),
            Pos2::new(x1 - r, y0),
            x1 - x0 - 2.0 * r,
        ),
        Piece::Arc(Pos2::new(x1 - r, y0 + r), r, -PI / 2.0, 0.0),
        Piece::Line(
            Pos2::new(x1, y0 + r),
            Pos2::new(x1, y1 - r),
            y1 - y0 - 2.0 * r,
        ),
        Piece::Arc(Pos2::new(x1 - r, y1 - r), r, 0.0, PI / 2.0),
        Piece::Line(
            Pos2::new(x1 - r, y1),
            Pos2::new(x0 + r, y1),
            x1 - x0 - 2.0 * r,
        ),
        Piece::Arc(Pos2::new(x0 + r, y1 - r), r, PI / 2.0, PI),
        Piece::Line(
            Pos2::new(x0, y1 - r),
            Pos2::new(x0, y0 + r),
            y1 - y0 - 2.0 * r,
        ),
        Piece::Arc(Pos2::new(x0 + r, y0 + r), r, PI, PI * 1.5),
    ];
    let mut lengths = [0.0f32; 8];
    for (i, piece) in pieces.iter().enumerate() {
        lengths[i] = match piece {
            Piece::Line(_, _, len) => *len,
            Piece::Arc(_, r, a0, a1) => (*r * (a1 - a0)).max(0.0),
        };
    }
    let total: f32 = lengths.iter().sum::<f32>().max(1.0);
    let mut points = Vec::with_capacity(count + 1);
    for k in 0..=count {
        let mut target = total * k as f32 / count as f32;
        let mut placed = false;
        for (i, piece) in pieces.iter().enumerate() {
            if target <= lengths[i] || i == 7 {
                let local = if lengths[i] > 0.0 {
                    (target / lengths[i]).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                points.push(match piece {
                    Piece::Line(a, b, _) => *a + (*b - *a) * local,
                    Piece::Arc(center, r, a0, a1) => {
                        let angle = a0 + (a1 - a0) * local;
                        *center + Vec2::new(angle.cos() * r, angle.sin() * r)
                    }
                });
                placed = true;
                break;
            }
            target -= lengths[i];
        }
        if !placed {
            points.push(rect.center());
        }
    }
    points
}

/// Arc lumineux tournant autour de la tuile active (équivalent de `zgRing`).
fn paint_rotating_ring(painter: &Painter, rect: Rect, radius: f32, seconds: f32) {
    let points = rounded_perimeter_points(rect, radius, 120);
    let head = (seconds / 3.6).fract() * TAU;
    let center = rect.center();
    let cyan = theme::ps_cyan();
    let white = Color32::WHITE;
    let gold = theme::ps_gold();
    let blend = |a: Color32, b: Color32, t: f32| theme::mix(a, b, t);
    for i in 0..points.len() - 1 {
        let mid = points[i] + (points[i + 1] - points[i]) * 0.5;
        let angle = (mid.y - center.y).atan2(mid.x - center.x);
        let frac = ((angle - head).rem_euclid(TAU)) / TAU;
        let (color, alpha) = if frac < 0.55 {
            continue;
        } else if frac < 0.72 {
            let t = (frac - 0.55) / 0.17;
            (cyan, t)
        } else if frac < 0.82 {
            let t = (frac - 0.72) / 0.10;
            (blend(cyan, white, t), 1.0)
        } else if frac < 0.88 {
            let t = (frac - 0.82) / 0.06;
            (blend(white, gold, t), 1.0)
        } else {
            let t = (frac - 0.88) / 0.12;
            (gold, 1.0 - t)
        };
        let c =
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha * 255.0) as u8);
        painter.line_segment([points[i], points[i + 1]], Stroke::new(2.4, c));
    }
}

#[derive(Debug, Clone, Copy)]
struct SettingsPopover {
    section: usize,
    group: usize,
    entry: usize,
    flat: usize,
    focus: usize,
    options: &'static [&'static str],
}

/// Actions du menu d'options d'un jeu (façon PS5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OptionAction {
    Launch,
    Close,
    CheckUpdates,
    Manage,
    Delete,
    Info,
    Copyright,
    Version,
}

/// Entrées affichées du menu d'options d'un jeu.
fn game_option_entries(running: bool) -> [(OptionAction, &'static str, OptionGlyph); 7] {
    [
        if running {
            (OptionAction::Close, "Fermer le jeu", OptionGlyph::Close)
        } else {
            (OptionAction::Launch, "Lancer le jeu", OptionGlyph::Play)
        },
        (
            OptionAction::CheckUpdates,
            "Vérifier les mises à jour",
            OptionGlyph::Updates,
        ),
        (
            OptionAction::Manage,
            "Gérer le contenu du jeu",
            OptionGlyph::Content,
        ),
        (OptionAction::Delete, "Supprimer", OptionGlyph::Delete),
        (OptionAction::Info, "Informations", OptionGlyph::Info),
        (
            OptionAction::Copyright,
            "Notes de propriété intellectuelle",
            OptionGlyph::Copyright,
        ),
        (
            OptionAction::Version,
            "Version du jeu",
            OptionGlyph::Version,
        ),
    ]
}

/// Menu d'options ouvert sur un jeu de la bibliothèque.
#[derive(Debug, Clone, Copy)]
struct GameOptions {
    game: usize,
    focus: usize,
}

/// Interface console branchée sur un moteur audio abstrait.
pub struct ConsoleScreen {
    state: ConsoleState,
    audio: Box<dyn AudioEngine>,
    scroll: Tween,
    carousel_position: isize,
    veil: Tween,
    veil_dir: f32,
    boot: Tween,
    boot_started: Option<Instant>,
    welcome_started: Option<Instant>,
    control_started: Option<Instant>,
    /// Icône et option focalisées dans le centre de contrôle.
    control_focus: usize,
    control_power_focus: usize,
    /// Début de la mise en veille (fondu de l'écran noir) et demande de sortie par clic.
    standby_started: Option<Instant>,
    quit_requested: bool,
    drawer_started: Option<Instant>,
    launch_started: Option<Instant>,
    toast_text: String,
    toast_until: Option<Instant>,
    last_status: String,
    popover: Option<SettingsPopover>,
    popover_anchor: Option<Rect>,
    /// Menu d'options PS5 d'un jeu (bibliothèque).
    options: Option<GameOptions>,
    /// Écran de fermeture d'un jeu : début, jeu concerné et écran de retour.
    closing_started: Option<Instant>,
    closing_game: Option<usize>,
    closing_return: Layer,
    /// Écran de retour après le fondu de lancement (accueil ou application Bibliothèque).
    launch_return: Layer,
    hold_boot: bool,
    /// État d'installation par jeu (les jaquettes de démo sont statiques).
    installed: Vec<bool>,
    /// Début de l'opération d'installation simulée dans le tiroir Lutris.
    op_started: Option<Instant>,
    /// Textures locales (héros, icônes, logos) chargées à la demande.
    media: MediaStore,
    /// Héros précédent pendant un fondu enchaîné (`Some(None)` = fond procédural précédent).
    hero_prev: Option<Option<&'static str>>,
    /// Progression 0 → 1 du fondu de héros en cours.
    hero_fade: Tween,
}

impl ConsoleScreen {
    pub fn new(mut audio: Box<dyn AudioEngine>) -> Self {
        let now = Instant::now();
        let mut boot = Tween::new(0.0, theme::BOOT_FADE);
        boot.to(1.0, now);
        audio.start_bgm(Path::new("bgm_home.flac"));
        let state = ConsoleState::default();
        let last_status = state.status.clone();
        Self {
            state,
            audio,
            scroll: Tween::new(carousel_scroll_target(0), 0.42),
            carousel_position: 0,
            veil: Tween::new(0.0, theme::VEIL_DURATION),
            veil_dir: 1.0,
            boot,
            boot_started: Some(now),
            welcome_started: None,
            control_started: None,
            control_focus: CC_HOME,
            control_power_focus: 0,
            standby_started: None,
            quit_requested: false,
            drawer_started: None,
            launch_started: None,
            toast_text: String::new(),
            toast_until: None,
            last_status,
            popover: None,
            popover_anchor: None,
            options: None,
            closing_started: None,
            closing_game: None,
            closing_return: Layer::Home,
            launch_return: Layer::Home,
            hold_boot: false,
            installed: GAMES.iter().map(|game| game.installed).collect(),
            op_started: None,
            media: MediaStore::new(),
            hero_prev: None,
            hero_fade: Tween::new(1.0, HERO_CROSSFADE_SECS),
        }
    }

    pub fn state(&self) -> &ConsoleState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut ConsoleState {
        &mut self.state
    }

    /// Prépare un état déterministe pour la capture d'écran de développement.
    pub fn prepare_scene(&mut self, scene: &str) {
        let now = Instant::now();
        self.state.layer = Layer::Home;
        self.state.tab = Tab::Games;
        self.state.game_index = 0;
        self.state.media_index = 0;
        self.state.settings_index = 0;
        self.state.settings_open = false;
        self.state.settings_group_index = 0;
        self.state.settings_option_index = 0;
        self.state.settings_focus_right = false;
        self.state.library_filter = LibraryFilter::All;
        self.state.library_sort = LibrarySort::Recent;
        self.state.library_index = 0;
        self.state.library_scroll = 0;
        self.state.library_filter_focus = false;
        self.state.library_app_focus = false;
        self.state.running_game = None;
        self.state.drawer = DrawerConfig::default();
        self.state.ambient = true;
        self.popover = None;
        self.popover_anchor = None;
        self.options = None;
        self.closing_started = None;
        self.closing_game = None;
        self.closing_return = Layer::Home;
        self.launch_return = Layer::Home;
        self.toast_until = None;
        self.hold_boot = false;
        self.installed = GAMES.iter().map(|game| game.installed).collect();
        self.op_started = None;
        self.carousel_position = 0;
        self.scroll = Tween::new(carousel_scroll_target(0), 0.42);
        self.veil = Tween::new(1.0, theme::VEIL_DURATION);
        self.veil_dir = 1.0;
        self.boot_started = None;
        self.welcome_started = None;
        self.hero_prev = None;
        self.hero_fade = Tween::new(1.0, HERO_CROSSFADE_SECS);
        self.toast_text.clear();
        self.toast_until = None;
        self.control_started = None;
        self.control_focus = CC_HOME;
        self.control_power_focus = 0;
        self.standby_started = None;
        self.quit_requested = false;
        self.drawer_started = None;
        self.launch_started = None;

        match scene {
            "boot" => {
                self.state.layer = Layer::Boot;
                self.hold_boot = true;
                self.boot = Tween::new(1.0, theme::BOOT_FADE);
                self.boot_started = Some(now - Duration::from_millis(1400));
            }
            "welcome" => {
                self.state.layer = Layer::Welcome;
                self.welcome_started = Some(now - Duration::from_millis(120));
            }
            "welcome-mid" => {
                self.state.layer = Layer::Welcome;
                self.welcome_started = Some(now - Duration::from_millis(720));
            }
            "login" => {
                self.state.layer = Layer::Home;
                self.toast_text = WELCOME_LOGIN_TOAST.to_owned();
                self.toast_until = Some(now + Duration::from_millis(3200));
            }
            "hero-fade" => {
                self.state.game_index = 1;
                self.carousel_position = 1;
                self.scroll = Tween::new(carousel_scroll_target(1), 0.42);
                self.hero_prev = Some(GAMES[0].media.hero);
                self.hero_fade = Tween::new(0.5, HERO_CROSSFADE_SECS);
            }
            "games2" => {
                self.state.game_index = 2;
                self.carousel_position = 2;
                self.scroll = Tween::new(carousel_scroll_target(2), 0.42);
            }
            "media" => self.state.tab = Tab::Media,
            "media2" => {
                self.state.tab = Tab::Media;
                self.state.media_index = 1;
                self.carousel_position = 1;
                self.scroll = Tween::new(carousel_scroll_target(1), 0.42);
            }
            "media3" => {
                self.state.tab = Tab::Media;
                self.state.media_index = 2;
                self.carousel_position = 2;
                self.scroll = Tween::new(carousel_scroll_target(2), 0.42);
            }
            "library" => {
                self.state.layer = Layer::Library;
                self.state.library_index = 0;
            }
            "library-b" => {
                self.state.layer = Layer::Library;
                self.state.library_index = 1;
            }
            "library-filters" => {
                self.state.layer = Layer::Library;
                self.state.library_index = 0;
                self.state.library_filter_focus = true;
            }
            "library-options" => {
                self.state.layer = Layer::Library;
                self.state.library_index = 0;
                self.state.running_game = Some(0);
                self.options = Some(GameOptions { game: 0, focus: 0 });
            }
            "home-library" => {
                self.state.layer = Layer::Home;
                let last = GAMES.len() - 1;
                self.state.game_index = last;
                self.state.library_app_focus = true;
                self.carousel_position = GAMES.len() as isize;
                self.scroll = Tween::new(carousel_scroll_target(self.carousel_position), 0.42);
            }
            "closing" => {
                self.state.layer = Layer::Closing;
                self.state.library_index = 0;
                self.state.running_game = Some(0);
                self.closing_game = Some(0);
                self.closing_return = Layer::Library;
                self.closing_started = Some(now - Duration::from_millis(420));
            }
            "settings" => {
                self.state.tab = Tab::Settings;
            }
            "settings-sub" => {
                self.state.tab = Tab::Settings;
                self.state.settings_index = 1;
                self.state.settings_open = true;
            }
            "settings-open" => {
                self.state.tab = Tab::Settings;
                self.state.settings_index = 1;
                self.state.settings_open = true;
                self.state.settings_focus_right = true;
                self.state.settings_option_index = 1;
            }
            "settings-popover" => {
                self.state.tab = Tab::Settings;
                self.state.settings_index = 1;
                self.state.settings_open = true;
                self.state.settings_focus_right = true;
                self.state.settings_option_index = 0;
                let entry = &SETTINGS_SECTIONS[1].groups[0].entries[0];
                self.popover = Some(SettingsPopover {
                    section: 1,
                    group: 0,
                    entry: 0,
                    flat: flat_index(1, 0, 0),
                    focus: 1,
                    options: entry.options,
                });
            }
            "drawer" => {
                self.state.layer = Layer::Drawer;
                self.state.drawer = DrawerConfig {
                    runner_index: 2,
                    dxvk: true,
                    vkd3d: true,
                    gamemode: true,
                    progress: 0.0,
                    running: false,
                    focus: 4,
                };
                self.drawer_started = Some(now - Duration::from_secs(1));
            }
            "drawer-progress" => {
                self.state.layer = Layer::Drawer;
                self.state.drawer = DrawerConfig {
                    runner_index: 2,
                    dxvk: true,
                    vkd3d: true,
                    gamemode: true,
                    progress: 0.62,
                    running: true,
                    focus: 4,
                };
                // Statique pour une capture déterministe (pas de minuterie).
                self.op_started = None;
                self.drawer_started = Some(now - Duration::from_secs(1));
            }
            "control" => {
                self.state.layer = Layer::Control;
                self.control_started = Some(now - Duration::from_secs(1));
                self.control_focus = CC_HOME;
            }
            "control-downloads" => {
                self.state.layer = Layer::Control;
                self.control_started = Some(now - Duration::from_secs(1));
                self.control_focus = CC_DOWNLOADS;
            }
            "control-account" => {
                self.state.layer = Layer::Control;
                self.control_started = Some(now - Duration::from_secs(1));
                self.control_focus = CC_ACCOUNT;
            }
            "control-power" => {
                self.state.layer = Layer::Control;
                self.control_started = Some(now - Duration::from_secs(1));
                self.control_focus = CC_POWER;
                self.control_power_focus = 0;
            }
            "standby" => {
                self.state.layer = Layer::Standby;
                self.standby_started = Some(now - Duration::from_secs(1));
            }
            "launch" => {
                self.state.layer = Layer::Launch;
                self.launch_started = Some(now - Duration::from_secs(3));
            }
            _ => {}
        }
        self.state.status = format!("Scène : {scene}");
        self.last_status = self.state.status.clone();
    }

    fn finish_boot(&mut self, now: Instant) {
        if self.state.layer != Layer::Boot {
            return;
        }
        // L'écran de démarrage laisse place à l'animation de bienvenue : la coque d'accueil
        // entre depuis le bas-droite pendant que joue l'audio de bienvenue.
        self.state.layer = Layer::Welcome;
        self.boot_started = None;
        self.welcome_started = Some(now);
        self.audio.play(Sfx::Welcome);
    }

    fn finish_welcome(&mut self, now: Instant) {
        if self.state.layer != Layer::Welcome {
            return;
        }
        self.state.layer = Layer::Home;
        self.welcome_started = None;
        self.toast_text = WELCOME_LOGIN_TOAST.to_owned();
        self.toast_until = Some(now + Duration::from_millis(3200));
        self.audio.play(Sfx::Notification);
    }

    fn finish_launch(&mut self) {
        if self.state.layer != Layer::Launch {
            return;
        }
        self.state.layer = self.launch_return;
        if self.launch_return == Layer::Library {
            self.state.library_filter_focus = false;
            self.clamp_library_selection();
        }
        self.launch_started = None;
        self.audio.play(Sfx::Cancel);
    }

    fn welcome_progress(&self, now: Instant) -> Option<f32> {
        if self.state.layer != Layer::Welcome {
            return None;
        }
        let elapsed = self
            .welcome_started
            .map(|started| now.saturating_duration_since(started).as_secs_f32())
            .unwrap_or(WELCOME_ENTER_SECS);
        Some((elapsed / WELCOME_ENTER_SECS).clamp(0.0, 1.0))
    }

    /// Lance un fondu enchaîné depuis le héros précédent vers celui de la sélection courante.
    fn begin_hero_transition(&mut self, previous_hero: Option<&'static str>, now: Instant) {
        let current_hero = self.current_media().hero;
        if previous_hero == current_hero {
            return;
        }
        self.hero_prev = Some(previous_hero);
        self.hero_fade = Tween::new(0.0, HERO_CROSSFADE_SECS);
        self.hero_fade.to(1.0, now);
    }

    /// Peint le fond (héros large ou repli procédural) avec fondu enchaîné éventuel.
    #[allow(clippy::too_many_arguments)]
    fn paint_background(
        &mut self,
        ctx: &egui::Context,
        painter: &Painter,
        bounds: Rect,
        now: Instant,
        style: crate::model::ArtStyle,
        phase: f32,
        dim: bool,
    ) {
        let mut target_pending = false;
        let current_hero = match self.current_media().hero {
            Some(path) => match self.media.hero_state(ctx, path) {
                crate::media::HeroState::Ready(hero) => Some(hero),
                crate::media::HeroState::Pending => {
                    target_pending = true;
                    None
                }
                crate::media::HeroState::Unavailable => None,
            },
            None => None,
        };
        if let Some(prev_state) = self.hero_prev {
            // Tant que le nouveau héros est en cours de décodage, le fondu reste sur l'ancienne
            // image (pas de retour transitoire au fond procédural), puis démarre dès qu'elle est prête.
            if target_pending {
                self.hero_prev = Some(prev_state);
                self.hero_fade = Tween::new(0.0, HERO_CROSSFADE_SECS);
                self.hero_fade.to(1.0, now);
            }
            let mix = self.hero_fade.value(now).clamp(0.0, 1.0);
            if !self.hero_fade.is_running(now) && mix >= 1.0 {
                self.hero_prev = None;
            }
            let old_hero = prev_state.and_then(|path| self.media.hero(ctx, path));
            match (current_hero.as_ref(), old_hero.as_ref()) {
                (Some(cur), Some(old)) => {
                    media::paint_hero_crossfade(painter, bounds, Some(old), cur, mix, true);
                    if dim {
                        media::paint_hero_dim(painter, bounds);
                    }
                }
                (Some(cur), None) if prev_state.is_some() => {
                    // Ancien héros indisponible : on affiche directement le nouveau.
                    media::paint_hero(painter, bounds, cur, true);
                    if dim {
                        media::paint_hero_dim(painter, bounds);
                    }
                }
                (Some(cur), None) => {
                    // Fondu depuis l'ancien fond procédural vers le nouveau héros.
                    art::paint_backdrop(painter, bounds, style, phase, false);
                    media::paint_hero_alpha(painter, bounds, cur, mix, true);
                    if dim {
                        media::paint_hero_dim(painter, bounds);
                    }
                }
                (None, Some(old)) => {
                    // Nouvelle cible sans héros : l'ancien héros s'efface sur le fond procédural.
                    art::paint_backdrop(painter, bounds, style, phase, false);
                    media::paint_hero_alpha(painter, bounds, old, 1.0 - mix, true);
                    if dim {
                        media::paint_hero_dim(painter, bounds);
                    }
                }
                (None, None) => {
                    art::paint_backdrop(painter, bounds, style, phase, dim);
                }
            }
            return;
        }
        if let Some(hero) = &current_hero {
            media::paint_hero(painter, bounds, hero, true);
            if dim {
                media::paint_hero_dim(painter, bounds);
            }
        } else {
            art::paint_backdrop(painter, bounds, style, phase, dim);
        }
    }

    fn start_veil(&mut self, now: Instant, dir: f32) {
        self.veil = Tween::new(0.0, theme::VEIL_DURATION);
        self.veil.to(1.0, now);
        self.veil_dir = if dir < 0.0 { -1.0 } else { 1.0 };
    }

    fn switch_tab(&mut self, tab: Tab, now: Instant) {
        self.switch_tab_with_sound(tab, now, Sfx::ChangePanel);
    }

    /// Change d'onglet avec un son dédié (clic d'onglet, gâchette suivante/précédente).
    fn switch_tab_with_sound(&mut self, tab: Tab, now: Instant, sound: Sfx) {
        if self.state.tab == tab {
            return;
        }
        let old = Tab::ALL
            .iter()
            .position(|t| *t == self.state.tab)
            .unwrap_or(0);
        let new = Tab::ALL.iter().position(|t| *t == tab).unwrap_or(0);
        let previous_hero = self.current_media().hero;
        self.popover = None;
        self.state.library_app_focus = false;
        self.state.tab = tab;
        match tab {
            Tab::Games => {
                self.carousel_position = self.state.game_index as isize;
                self.scroll = Tween::new(carousel_scroll_target(self.carousel_position), 0.42);
            }
            Tab::Media => {
                self.carousel_position = self.state.media_index as isize;
                self.scroll = Tween::new(carousel_scroll_target(self.carousel_position), 0.42);
            }
            _ => {}
        }
        self.state.settings_open = false;
        self.state.settings_focus_right = false;
        self.state.settings_group_index = 0;
        self.state.settings_option_index = 0;
        self.begin_hero_transition(previous_hero, now);
        self.start_veil(now, if new >= old { 1.0 } else { -1.0 });
        self.state.status = format!("Onglet : {}", tab.label());
        self.audio.play(sound);
    }

    fn step_carousel(&mut self, games: bool, direction: isize, now: Instant) {
        let previous_hero = self.current_media().hero;
        if games {
            // Les jeux sont suivis de la tuile-application « Bibliothèque de jeux ».
            let total = (GAMES.len() + 1) as isize;
            let next_position = self.carousel_position.saturating_add(direction);
            let next_mod = next_position.rem_euclid(total) as usize;
            if next_mod == GAMES.len() {
                self.state.library_app_focus = true;
            } else {
                self.state.library_app_focus = false;
                self.state.game_index = next_mod;
            }
            self.carousel_position = next_position;
        } else {
            let next = next_carousel_index(self.state.media_index, direction, MEDIA.len());
            self.state.media_index = next;
            self.carousel_position = self.carousel_position.saturating_add(direction);
        }
        self.begin_hero_transition(previous_hero, now);
        self.scroll
            .to(carousel_scroll_target(self.carousel_position), now);
        self.start_veil(now, direction as f32);
        self.audio.play(Sfx::FocusMove);
    }

    fn game_installed(&self, index: usize) -> bool {
        self.installed
            .get(index)
            .copied()
            .unwrap_or_else(|| GAMES.get(index).map(|g| g.installed).unwrap_or(false))
    }

    fn launch_current(&mut self, now: Instant) {
        self.popover = None;
        match self.state.tab {
            Tab::Games => {
                if self.state.library_app_focus {
                    self.open_library(now);
                    return;
                }
                let index = self.state.game_index.min(GAMES.len() - 1);
                if !self.game_installed(index) {
                    // Comme dans le concept : un jeu non installé ouvre le tiroir Lutris.
                    self.open_drawer(now);
                    return;
                }
                self.state.running_game = Some(index);
                self.start_launch(GAMES[index].title, now);
            }
            Tab::Media => {
                let index = self.state.media_index.min(MEDIA.len() - 1);
                self.start_launch(MEDIA[index].title, now);
            }
            Tab::Settings => self.handle_settings_confirm(),
        }
    }

    fn start_launch(&mut self, title: &str, now: Instant) {
        self.popover = None;
        self.op_started = None;
        self.launch_return = if self.state.layer == Layer::Library {
            Layer::Library
        } else {
            Layer::Home
        };
        self.state.layer = Layer::Launch;
        self.launch_started = Some(now);
        self.state.status = format!("Lancement : {title}");
        self.audio.play(Sfx::Launch);
    }

    fn open_drawer(&mut self, now: Instant) {
        if self.state.tab != Tab::Games {
            return;
        }
        let game = GAMES[self.state.game_index.min(GAMES.len() - 1)];
        let runner_index = RUNNERS.iter().position(|r| *r == game.runner).unwrap_or(0);
        self.state.drawer = DrawerConfig {
            runner_index,
            dxvk: true,
            vkd3d: true,
            gamemode: true,
            progress: 0.0,
            running: false,
            focus: 4,
        };
        self.state.layer = Layer::Drawer;
        self.drawer_started = Some(now);
        self.op_started = None;
        self.audio.play(Sfx::OpenOptionMenu);
    }

    fn drawer_activate(&mut self, now: Instant) {
        match self.state.drawer.focus {
            0 => {
                self.state.drawer.runner_index =
                    (self.state.drawer.runner_index + 1) % RUNNERS.len();
                self.audio.play(Sfx::FocusMove);
                return;
            }
            1 => {
                self.state.drawer.dxvk = !self.state.drawer.dxvk;
                self.play_toggle_sound(self.state.drawer.dxvk);
                return;
            }
            2 => {
                self.state.drawer.vkd3d = !self.state.drawer.vkd3d;
                self.play_toggle_sound(self.state.drawer.vkd3d);
                return;
            }
            3 => {
                self.state.drawer.gamemode = !self.state.drawer.gamemode;
                self.play_toggle_sound(self.state.drawer.gamemode);
                return;
            }
            _ => {}
        }
        if self.state.drawer.running {
            self.state.drawer.running = false;
            self.state.drawer.progress = 0.0;
            self.op_started = None;
            self.state.status = "Installation annulée (revert)".to_owned();
            self.audio.play(Sfx::Cancel);
            return;
        }
        let index = self.state.game_index.min(GAMES.len() - 1);
        let game = GAMES[index];
        if self.game_installed(index) {
            self.state.running_game = Some(index);
            self.start_launch(game.title, now);
        } else {
            self.state.drawer.running = true;
            self.state.drawer.progress = 0.0;
            self.op_started = Some(now);
            self.state.status = "Installation via le pont...".to_owned();
            self.audio.play(Sfx::OpenOptionMenu);
        }
    }

    /// Avance l'installation simulée du tiroir Lutris (2,2 s, comme les 10 % / 220 ms du concept).
    fn tick_install(&mut self, now: Instant) -> bool {
        if self.state.layer != Layer::Drawer || !self.state.drawer.running {
            return false;
        }
        let Some(started) = self.op_started else {
            return false;
        };
        let progress = (now.saturating_duration_since(started).as_secs_f32() / 2.2).clamp(0.0, 1.0);
        self.state.drawer.progress = progress;
        if progress >= 1.0 {
            let index = self.state.game_index.min(GAMES.len() - 1);
            if index < self.installed.len() {
                self.installed[index] = true;
            }
            self.state.drawer.running = false;
            self.state.drawer.progress = 0.0;
            self.op_started = None;
            self.state.status = format!("{} installé", GAMES[index].title);
            self.audio.play(Sfx::AchievementToast);
            return false;
        }
        true
    }

    fn play_toggle_sound(&mut self, on: bool) {
        self.audio
            .play(if on { Sfx::SwitchOn } else { Sfx::SwitchOff });
    }

    fn handle_drawer(&mut self, action: Action, now: Instant) -> bool {
        match action {
            Action::Up => {
                self.state.drawer.focus = (self.state.drawer.focus + 4) % 5;
                self.audio.play(Sfx::FocusMove);
            }
            Action::Down => {
                self.state.drawer.focus = (self.state.drawer.focus + 1) % 5;
                self.audio.play(Sfx::FocusMove);
            }
            Action::Left | Action::Right => {
                let dir = if matches!(action, Action::Right) {
                    1isize
                } else {
                    -1isize
                };
                match self.state.drawer.focus {
                    0 => {
                        let len = RUNNERS.len() as isize;
                        self.state.drawer.runner_index =
                            (self.state.drawer.runner_index as isize + dir).rem_euclid(len)
                                as usize;
                        self.audio.play(Sfx::FocusMove);
                    }
                    1 => {
                        self.state.drawer.dxvk = !self.state.drawer.dxvk;
                        self.play_toggle_sound(self.state.drawer.dxvk);
                    }
                    2 => {
                        self.state.drawer.vkd3d = !self.state.drawer.vkd3d;
                        self.play_toggle_sound(self.state.drawer.vkd3d);
                    }
                    3 => {
                        self.state.drawer.gamemode = !self.state.drawer.gamemode;
                        self.play_toggle_sound(self.state.drawer.gamemode);
                    }
                    _ => {}
                }
            }
            Action::Accept => self.drawer_activate(now),
            Action::Back => {
                self.state.layer = Layer::Home;
                self.audio.play(Sfx::CloseOptionMenu);
            }
            Action::Start => {
                self.state.layer = Layer::Home;
                self.audio.play(Sfx::CloseOptionMenu);
            }
            _ => {}
        }
        false
    }

    fn entry_value(&self, section: usize, group: usize, entry: usize) -> String {
        let item: &SettingsEntry = &SETTINGS_SECTIONS[section].groups[group].entries[entry];
        if item.options.is_empty() {
            item.value.to_owned()
        } else {
            let flat = flat_index(section, group, entry);
            let choice = self
                .state
                .settings_choice
                .get(flat)
                .copied()
                .unwrap_or(0)
                .min(item.options.len() - 1);
            item.options[choice].to_owned()
        }
    }

    fn apply_choice(
        &mut self,
        section: usize,
        group: usize,
        entry: usize,
        flat: usize,
        index: usize,
    ) {
        let item = &SETTINGS_SECTIONS[section].groups[group].entries[entry];
        let option = item.options.get(index).copied().unwrap_or("");
        if self.state.settings_choice.len() <= flat {
            self.state.settings_choice.resize(flat + 1, 0);
        }
        self.state.settings_choice[flat] = index;
        if item.label == "Animations ambiantes" {
            self.state.ambient = index == 0;
        }
        self.state.status = format!("{} : {option}", item.label);
        self.popover = None;
        self.audio.play(Sfx::Confirm);
    }

    fn handle_popover(&mut self, action: Action) -> bool {
        let Some(mut pop) = self.popover else {
            return false;
        };
        let len = pop.options.len().max(1);
        match action {
            Action::Up => {
                pop.focus = (pop.focus + len - 1) % len;
                self.popover = Some(pop);
                self.audio.play(Sfx::FocusMove);
            }
            Action::Down => {
                pop.focus = (pop.focus + 1) % len;
                self.popover = Some(pop);
                self.audio.play(Sfx::FocusMove);
            }
            Action::Accept => {
                self.apply_choice(pop.section, pop.group, pop.entry, pop.flat, pop.focus);
            }
            Action::Back | Action::Left => {
                self.popover = None;
                self.audio.play(Sfx::CloseOptionMenu);
            }
            _ => {}
        }
        false
    }

    fn open_settings_section(&mut self, index: usize) {
        self.state.settings_index = index.min(SETTINGS_SECTIONS.len() - 1);
        self.state.settings_open = true;
        self.state.settings_group_index = 0;
        self.state.settings_option_index = 0;
        self.state.settings_focus_right = false;
        self.popover = None;
        let label = SETTINGS_SECTIONS[self.state.settings_index].label;
        self.state.status = format!("Réglages : {label}");
        self.audio.play(Sfx::ChangePanelAlt);
    }

    fn handle_settings_confirm(&mut self) {
        if !self.state.settings_open {
            self.open_settings_section(self.state.settings_index);
            return;
        }
        if !self.state.settings_focus_right {
            self.state.settings_focus_right = true;
            self.state.settings_option_index = 0;
            self.audio.play(Sfx::Confirm);
            return;
        }
        let section = self.state.settings_index.min(SETTINGS_SECTIONS.len() - 1);
        let groups = SETTINGS_SECTIONS[section].groups;
        let group = self.state.settings_group_index.min(groups.len() - 1);
        let entries = groups[group].entries;
        let entry = self.state.settings_option_index.min(entries.len() - 1);
        let item = &entries[entry];
        if item.options.is_empty() {
            self.state.status = format!("{} : {}", item.label, item.value);
            self.audio.play(Sfx::DialogNeutral);
        } else {
            let flat = flat_index(section, group, entry);
            let current = self
                .state
                .settings_choice
                .get(flat)
                .copied()
                .unwrap_or(0)
                .min(item.options.len() - 1);
            self.popover = Some(SettingsPopover {
                section,
                group,
                entry,
                flat,
                focus: current,
                options: item.options,
            });
            self.audio.play(Sfx::OpenOptionMenu);
        }
    }

    fn handle_settings_dir(&mut self, action: Action) {
        if !self.state.settings_open {
            if matches!(action, Action::Up | Action::Down) {
                let dir = if matches!(action, Action::Down) {
                    1isize
                } else {
                    -1isize
                };
                let len = SETTINGS_SECTIONS.len() as isize;
                self.state.settings_index =
                    (self.state.settings_index as isize + dir).rem_euclid(len) as usize;
                self.audio.play(Sfx::FocusMove);
            } else if matches!(action, Action::Right) {
                self.open_settings_section(self.state.settings_index);
            }
            return;
        }
        let section = self.state.settings_index.min(SETTINGS_SECTIONS.len() - 1);
        let groups = SETTINGS_SECTIONS[section].groups;
        if !self.state.settings_focus_right {
            match action {
                Action::Up | Action::Down => {
                    let dir = if matches!(action, Action::Down) {
                        1isize
                    } else {
                        -1isize
                    };
                    let len = groups.len() as isize;
                    self.state.settings_group_index =
                        (self.state.settings_group_index as isize + dir).rem_euclid(len) as usize;
                    self.state.settings_option_index = 0;
                    self.audio.play(Sfx::FocusMove);
                }
                Action::Right => {
                    self.state.settings_focus_right = true;
                    self.state.settings_option_index = 0;
                    self.audio.play(Sfx::FocusMove);
                }
                Action::Left => {
                    self.state.settings_open = false;
                    self.state.settings_focus_right = false;
                    self.popover = None;
                    self.audio.play(Sfx::CloseOptionMenu);
                }
                _ => {}
            }
        } else {
            let group = self.state.settings_group_index.min(groups.len() - 1);
            let entries = groups[group].entries;
            match action {
                Action::Up | Action::Down => {
                    let dir = if matches!(action, Action::Down) {
                        1isize
                    } else {
                        -1isize
                    };
                    let len = entries.len().max(1) as isize;
                    self.state.settings_option_index =
                        (self.state.settings_option_index as isize + dir).rem_euclid(len) as usize;
                    self.audio.play(Sfx::FocusMove);
                }
                Action::Left => {
                    self.state.settings_focus_right = false;
                    self.audio.play(Sfx::FocusMove);
                }
                _ => {}
            }
        }
    }

    fn handle_settings_back(&mut self) {
        if self.state.settings_open {
            self.state.settings_open = false;
            self.state.settings_focus_right = false;
            self.popover = None;
            self.audio.play(Sfx::CloseOptionMenu);
        } else {
            self.audio.play(Sfx::Cancel);
        }
    }

    /// Jeux visibles dans la bibliothèque, filtrés puis triés.
    fn library_items(&self) -> Vec<usize> {
        let mut items: Vec<usize> = GAMES
            .iter()
            .enumerate()
            .filter(|(index, game)| match self.state.library_filter {
                LibraryFilter::All => true,
                LibraryFilter::Installed => self.game_installed(*index),
                LibraryFilter::Wine => !game.is_native(),
                LibraryFilter::Native => game.is_native(),
            })
            .map(|(index, _)| index)
            .collect();
        match self.state.library_sort {
            LibrarySort::Recent => {}
            LibrarySort::Alpha => items.sort_by(|a, b| {
                GAMES[*a]
                    .title
                    .to_lowercase()
                    .cmp(&GAMES[*b].title.to_lowercase())
            }),
            LibrarySort::Hours => items.sort_by(|a, b| {
                let hours = |title: &str| -> f32 {
                    title.trim_end_matches(" h").parse::<f32>().unwrap_or(0.0)
                };
                hours(GAMES[*b].hours)
                    .partial_cmp(&hours(GAMES[*a].hours))
                    .unwrap_or(std::cmp::Ordering::Equal)
            }),
        }
        items
    }

    /// Garde une sélection visible après un changement de filtre, de tri ou une suppression.
    fn clamp_library_selection(&mut self) {
        let items = self.library_items();
        if items.is_empty() {
            return;
        }
        if !items.contains(&self.state.library_index) {
            self.state.library_index = items[0];
        }
    }

    /// Ouvre l'application « Bibliothèque de jeux » depuis l'accueil.
    fn open_library(&mut self, now: Instant) {
        let previous_hero = self.current_media().hero;
        self.options = None;
        self.popover = None;
        self.state.layer = Layer::Library;
        self.state.library_filter_focus = false;
        let items = self.library_items();
        if items.contains(&self.state.game_index) {
            self.state.library_index = self.state.game_index;
        } else {
            self.state.library_index = items.first().copied().unwrap_or(0);
        }
        self.state.library_scroll = 0;
        self.begin_hero_transition(previous_hero, now);
        self.state.status = "Application : Bibliothèque de jeux".to_owned();
        self.audio.play(Sfx::OpenOptionMenu);
    }

    /// Referme la bibliothèque et retrouve l'accueil, jeu sélectionné aligné sur la grille.
    fn close_library(&mut self, now: Instant) {
        let selected = self.state.library_index.min(GAMES.len() - 1);
        self.options = None;
        self.state.layer = Layer::Home;
        self.state.tab = Tab::Games;
        self.state.library_filter_focus = false;
        self.state.library_app_focus = false;
        self.state.game_index = selected;
        self.carousel_position = selected as isize;
        self.scroll = Tween::new(carousel_scroll_target(self.carousel_position), 0.42);
        self.start_veil(now, -1.0);
        self.state.status = "Accueil".to_owned();
        self.audio.play(Sfx::CloseOptionMenu);
    }

    fn select_library(&mut self, target: usize, now: Instant) {
        if target == self.state.library_index {
            return;
        }
        let previous_hero = self.current_media().hero;
        self.state.library_index = target;
        self.begin_hero_transition(previous_hero, now);
        self.audio.play(Sfx::FocusMove);
    }

    /// Lance le jeu sélectionné depuis la bibliothèque (ou ouvre Lutris s'il n'est pas installé).
    fn launch_library_game(&mut self, index: usize, now: Instant) {
        self.options = None;
        let index = index.min(GAMES.len() - 1);
        if !self.game_installed(index) {
            self.state.game_index = index;
            self.open_drawer(now);
            return;
        }
        self.state.running_game = Some(index);
        self.state.game_index = index;
        self.start_launch(GAMES[index].title, now);
    }

    /// Démarre l'écran « Fermeture du jeu ou de l'application… » (façon PS5).
    fn start_closing(&mut self, game: usize, now: Instant) {
        let game = game.min(GAMES.len() - 1);
        let return_layer = match self.state.layer {
            Layer::Library => Layer::Library,
            _ => Layer::Home,
        };
        self.options = None;
        self.popover = None;
        self.state.layer = Layer::Closing;
        self.closing_game = Some(game);
        self.closing_return = return_layer;
        self.closing_started = Some(now);
        self.state.status = format!("Fermeture de {}", GAMES[game].title);
        self.audio.play(Sfx::CloseOptionMenu);
    }

    fn closing_progress(&self, now: Instant) -> f32 {
        self.closing_started
            .map(|started| {
                (now.saturating_duration_since(started).as_secs_f32() / CLOSING_DURATION_SECS)
                    .clamp(0.0, 1.0)
            })
            .unwrap_or(1.0)
    }

    fn finish_closing(&mut self, _now: Instant) {
        if self.state.layer != Layer::Closing {
            return;
        }
        let closed = self.closing_game.or(self.state.running_game);
        self.closing_started = None;
        self.closing_game = None;
        self.state.running_game = None;
        let return_layer = match self.closing_return {
            Layer::Library => Layer::Library,
            _ => Layer::Home,
        };
        if return_layer == Layer::Library {
            if let Some(index) = closed {
                self.state.library_index = index.min(GAMES.len() - 1);
            }
            self.state.layer = Layer::Library;
            self.state.library_filter_focus = false;
            self.state.tab = Tab::Games;
        } else {
            self.state.layer = Layer::Home;
        }
        self.state.status = closed
            .map(|index| format!("{} fermé", GAMES[index].title))
            .unwrap_or_else(|| "Jeu fermé".to_owned());
        self.audio.play(Sfx::Notification);
    }

    fn open_options_for_selected(&mut self) {
        let game = self.state.library_index.min(GAMES.len() - 1);
        self.options = Some(GameOptions { game, focus: 0 });
        self.audio.play(Sfx::OpenOptionMenu);
    }

    /// Navigue dans le menu d'options PS5 d'un jeu.
    fn handle_options(&mut self, action: Action, now: Instant) -> bool {
        let Some(mut menu) = self.options else {
            return false;
        };
        let game = menu.game.min(GAMES.len() - 1);
        let entries = game_option_entries(self.state.running_game == Some(game));
        let len = entries.len();
        match action {
            Action::Up => {
                menu.focus = (menu.focus + len - 1) % len;
                self.options = Some(menu);
                self.audio.play(Sfx::FocusMove);
            }
            Action::Down => {
                menu.focus = (menu.focus + 1) % len;
                self.options = Some(menu);
                self.audio.play(Sfx::FocusMove);
            }
            Action::Accept => {
                let (option, _, _) = entries[menu.focus.min(len - 1)];
                self.run_option_action(option, game, now);
            }
            Action::Back | Action::Start => {
                self.options = None;
                self.audio.play(Sfx::CloseOptionMenu);
            }
            Action::Mute => self.toggle_mute(),
            _ => {}
        }
        false
    }

    fn run_option_action(&mut self, action: OptionAction, game: usize, now: Instant) {
        let game = game.min(GAMES.len() - 1);
        let entry = GAMES[game];
        match action {
            OptionAction::Launch => self.launch_library_game(game, now),
            OptionAction::Close => self.start_closing(game, now),
            OptionAction::CheckUpdates => {
                self.options = None;
                self.state.status = if self.game_installed(game) {
                    format!("{} : vous disposez de la dernière version", entry.title)
                } else {
                    format!("{} n'est pas installé", entry.title)
                };
                self.audio.play(Sfx::Notification);
            }
            OptionAction::Manage => {
                self.options = None;
                self.state.tab = Tab::Games;
                self.state.game_index = game;
                self.open_drawer(now);
            }
            OptionAction::Delete => {
                self.options = None;
                if self.state.running_game == Some(game) {
                    self.state.status = format!("{} est en cours d'exécution", entry.title);
                    self.audio.play(Sfx::Cancel);
                } else if self.game_installed(game) {
                    if game < self.installed.len() {
                        self.installed[game] = false;
                    }
                    self.state.status = format!("{} supprimé (simulation)", entry.title);
                    self.clamp_library_selection();
                    self.audio.play(Sfx::Cancel);
                } else {
                    self.state.status = format!("{} n'est pas installé", entry.title);
                    self.audio.play(Sfx::DialogNeutral);
                }
            }
            OptionAction::Info => {
                self.options = None;
                self.state.status = format!(
                    "{} · {} · {} de jeu · {}",
                    entry.title,
                    if entry.is_native() {
                        "Natif Linux"
                    } else {
                        "PC (Wine / Proton)"
                    },
                    entry.hours,
                    if self.game_installed(game) {
                        "Installé"
                    } else {
                        "Non installé"
                    }
                );
                self.audio.play(Sfx::DialogNeutral);
            }
            OptionAction::Copyright => {
                self.options = None;
                self.state.status = format!(
                    "{} · © 2026 Éditeur du jeu · Tous droits réservés (démonstration)",
                    entry.title
                );
                self.audio.play(Sfx::DialogNeutral);
            }
            OptionAction::Version => {
                self.options = None;
                self.state.status = format!("{} · version 1.0.0 · {}", entry.title, entry.runner);
                self.audio.play(Sfx::DialogNeutral);
            }
        }
    }

    /// Navigation clavier/manette dans l'application Bibliothèque de jeux.
    fn handle_library(&mut self, action: Action, now: Instant) -> bool {
        if matches!(action, Action::Mute) {
            self.toggle_mute();
            return false;
        }
        if self.options.is_some() {
            return self.handle_options(action, now);
        }
        match action {
            Action::Back => {
                if self.state.library_filter_focus {
                    self.state.library_filter_focus = false;
                    self.audio.play(Sfx::FocusMove);
                } else {
                    self.close_library(now);
                }
                return false;
            }
            Action::Sort => {
                self.state.library_sort = self.state.library_sort.next();
                self.state.library_scroll = 0;
                self.clamp_library_selection();
                self.state.status = format!("Tri : {}", self.state.library_sort.label());
                self.audio.play(Sfx::SliderDown);
                return false;
            }
            _ => {}
        }
        let items = self.library_items();
        if items.is_empty() {
            return false;
        }
        if self.state.library_filter_focus {
            match action {
                Action::Left | Action::Right => {
                    let dir = if matches!(action, Action::Right) {
                        1isize
                    } else {
                        -1isize
                    };
                    let index = LibraryFilter::ALL
                        .iter()
                        .position(|f| *f == self.state.library_filter)
                        .unwrap_or(0) as isize;
                    let count = LibraryFilter::ALL.len() as isize;
                    self.state.library_filter =
                        LibraryFilter::ALL[(index + dir).rem_euclid(count) as usize];
                    self.state.library_scroll = 0;
                    self.clamp_library_selection();
                    self.state.status = format!("Filtre : {}", self.state.library_filter.label());
                    self.audio.play(if dir > 0 {
                        Sfx::SliderDown
                    } else {
                        Sfx::SliderUp
                    });
                }
                Action::Down | Action::Up | Action::Accept => {
                    self.state.library_filter_focus = false;
                    self.audio.play(Sfx::FocusMove);
                }
                Action::Details | Action::Start => {
                    self.state.library_filter_focus = false;
                    self.open_options_for_selected();
                }
                _ => {}
            }
            return false;
        }
        let current = items
            .iter()
            .position(|index| *index == self.state.library_index)
            .unwrap_or(0);
        match action {
            Action::Left | Action::Right => {
                let dir = if matches!(action, Action::Right) {
                    1isize
                } else {
                    -1isize
                };
                let next = (current as isize + dir).rem_euclid(items.len() as isize) as usize;
                self.select_library(items[next], now);
            }
            Action::Up => {
                if current < LIBRARY_COLS {
                    self.state.library_filter_focus = true;
                    self.audio.play(Sfx::FocusMove);
                } else {
                    self.select_library(items[current - LIBRARY_COLS], now);
                }
            }
            Action::Down => {
                if current + LIBRARY_COLS < items.len() {
                    self.select_library(items[current + LIBRARY_COLS], now);
                }
            }
            Action::Accept => {
                self.launch_library_game(self.state.library_index, now);
            }
            Action::Details | Action::Start => self.open_options_for_selected(),
            _ => {}
        }
        false
    }

    fn handle_closing(&mut self, action: Action, now: Instant) -> bool {
        match action {
            Action::Mute => self.toggle_mute(),
            Action::Accept | Action::Back | Action::Start => self.finish_closing(now),
            _ => {}
        }
        false
    }

    /// Traite une action. Renvoie `true` si l'application doit se fermer.
    pub fn handle(&mut self, action: Action, now: Instant) -> bool {
        if matches!(action, Action::Quit) {
            return true;
        }
        if self.state.layer == Layer::Standby {
            // En veille, n'importe quelle action réveille la console.
            self.state.layer = Layer::Home;
            self.standby_started = None;
            self.audio.play(Sfx::SwitchOn);
            self.audio.start_bgm(Path::new("bgm_home.flac"));
            return false;
        }
        match self.state.layer {
            Layer::Boot => {
                if matches!(action, Action::Accept | Action::Back | Action::Start) {
                    self.finish_boot(now);
                }
                return false;
            }
            Layer::Welcome => {
                if matches!(action, Action::Accept | Action::Back | Action::Start) {
                    self.finish_welcome(now);
                }
                return false;
            }
            Layer::Control => return self.handle_control(action, now),
            Layer::Standby => return false,
            Layer::Drawer => return self.handle_drawer(action, now),
            Layer::Library => return self.handle_library(action, now),
            Layer::Closing => return self.handle_closing(action, now),
            Layer::Launch => {
                if matches!(action, Action::Back | Action::Accept) {
                    self.finish_launch();
                }
                return false;
            }
            Layer::Home => {}
        }

        if self.popover.is_some() {
            return self.handle_popover(action);
        }

        match action {
            Action::NextTab => {
                let next = self.state.tab.next();
                self.switch_tab_with_sound(next, now, Sfx::TabNext);
            }
            Action::PrevTab => {
                let prev = self.state.tab.prev();
                self.switch_tab_with_sound(prev, now, Sfx::TabPrev);
            }
            Action::Left | Action::Right => {
                let dir = if matches!(action, Action::Right) {
                    1isize
                } else {
                    -1isize
                };
                match self.state.tab {
                    Tab::Games => self.step_carousel(true, dir, now),
                    Tab::Media => self.step_carousel(false, dir, now),
                    Tab::Settings => self.handle_settings_dir(action),
                }
            }
            Action::Up | Action::Down => {
                if self.state.tab == Tab::Settings {
                    self.handle_settings_dir(action);
                }
            }
            Action::Accept => match self.state.tab {
                Tab::Games | Tab::Media => self.launch_current(now),
                Tab::Settings => self.handle_settings_confirm(),
            },
            Action::Back => match self.state.tab {
                Tab::Settings => self.handle_settings_back(),
                _ => {
                    self.state.status = "Retour".to_owned();
                    self.audio.play(Sfx::Cancel);
                }
            },
            Action::Details => {
                if self.state.tab == Tab::Games && !self.state.library_app_focus {
                    self.open_drawer(now);
                }
            }
            Action::Start => {
                self.open_control(now);
            }
            Action::Mute => {
                self.toggle_mute();
            }
            Action::Sort => {}
            Action::Quit => return true,
        }
        false
    }

    /// Ouvre le centre de contrôle minimaliste sur l'accueil.
    fn open_control(&mut self, now: Instant) {
        self.state.layer = Layer::Control;
        self.control_started = Some(now);
        self.control_focus = CC_HOME;
        self.control_power_focus = 0;
        self.audio.play(Sfx::OpenControlCenter);
    }

    fn close_control(&mut self) {
        self.state.layer = Layer::Home;
        self.audio.play(Sfx::CloseControlCenter);
    }

    fn toggle_mute(&mut self) {
        self.state.muted = !self.state.muted;
        self.audio.set_muted(self.state.muted);
        self.state.status = if self.state.muted {
            "Son : OFF".to_owned()
        } else {
            "Son : ON".to_owned()
        };
        self.play_toggle_sound(!self.state.muted);
    }

    /// Titre et index de l'entrée « Utilisateur actif » des réglages, source unique du compte.
    fn account_entry(&self) -> Option<(usize, usize, usize)> {
        let section = SETTINGS_SECTIONS
            .iter()
            .position(|section| section.id == "users")?;
        let group = SETTINGS_SECTIONS[section]
            .groups
            .iter()
            .position(|group| group.entries.iter().any(|e| e.label == "Utilisateur actif"))?;
        let entry = SETTINGS_SECTIONS[section].groups[group]
            .entries
            .iter()
            .position(|e| e.label == "Utilisateur actif")?;
        Some((section, group, entry))
    }

    fn account_value(&self) -> String {
        self.account_entry()
            .map(|(section, group, entry)| self.entry_value(section, group, entry))
            .unwrap_or_else(|| "ZeedeFi".to_owned())
    }

    /// Passe au compte suivant (réglage « Utilisateur actif ») et affiche un toast système.
    fn cycle_account(&mut self) {
        let Some((section, group, entry)) = self.account_entry() else {
            return;
        };
        let item = &SETTINGS_SECTIONS[section].groups[group].entries[entry];
        if item.options.is_empty() {
            return;
        }
        let flat = flat_index(section, group, entry);
        if self.state.settings_choice.len() <= flat {
            self.state.settings_choice.resize(flat + 1, 0);
        }
        let next = (self.state.settings_choice[flat] + 1) % item.options.len();
        self.state.settings_choice[flat] = next;
        self.state.status = format!("Compte : {}", item.options[next]);
        self.audio.play(Sfx::Confirm);
    }

    /// Entre en veille : écran noir, musique coupée, reprise sur n'importe quelle action.
    fn enter_standby(&mut self, now: Instant) {
        self.state.layer = Layer::Standby;
        self.standby_started = Some(now);
        self.audio.stop_bgm();
        self.audio.play(Sfx::SwitchOff);
    }

    /// Navigation clavier/manette dans le centre de contrôle.
    fn handle_control(&mut self, action: Action, now: Instant) -> bool {
        match action {
            Action::Left | Action::Right => {
                let dir = if matches!(action, Action::Right) {
                    1isize
                } else {
                    -1isize
                };
                let count = CONTROL_ITEMS.len() as isize;
                self.control_focus = (self.control_focus as isize + dir).rem_euclid(count) as usize;
                if self.control_focus == CC_POWER {
                    self.control_power_focus = 0;
                }
                self.audio.play(Sfx::FocusMove);
            }
            Action::Up | Action::Down => {
                if self.control_focus == CC_POWER {
                    self.control_power_focus = 1 - self.control_power_focus.min(1);
                    self.audio.play(Sfx::FocusMove);
                }
            }
            Action::Accept => match self.control_focus {
                CC_HOME => self.close_control(),
                CC_DOWNLOADS => self.audio.play(Sfx::Notification),
                CC_ACCOUNT => self.cycle_account(),
                CC_SOUND => self.toggle_mute(),
                CC_POWER => {
                    if self.control_power_focus == 0 {
                        self.enter_standby(now);
                    } else {
                        return true;
                    }
                }
                _ => self.close_control(),
            },
            Action::Back | Action::Start => self.close_control(),
            Action::Mute => self.toggle_mute(),
            _ => {}
        }
        false
    }

    /// Vrai si l'utilisateur a demandé « Éteindre » depuis le centre de contrôle.
    pub fn take_quit_request(&mut self) -> bool {
        std::mem::take(&mut self.quit_requested)
    }
}

fn boot_rand(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*seed >> 8) as f32) / 16_777_216.0
}

/// `zgLaunch 14s 1s ease-in-out infinite alternate` : échelle de respiration de l'écran
/// de lancement (1 → 1,06), inactive si les animations ambiantes sont désactivées.
fn launch_breath_scale(elapsed: f32, ambient: bool) -> f32 {
    if !ambient || elapsed <= 1.0 {
        return 1.0;
    }
    let smooth = |q: f32| q * q * (3.0 - 2.0 * q);
    let cycles = (elapsed - 1.0) / 14.0;
    let iteration = cycles.floor();
    let p = cycles.fract();
    let eased = if (iteration as i64) % 2 == 0 {
        smooth(p)
    } else {
        smooth(1.0 - p)
    };
    1.0 + 0.06 * eased
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Vignettage de la scène : pied de page sombre (lisibilité du dock) et bord gauche adouci
/// (lisibilité des titres), pour que le héros respire sans jamais noyer le texte.
fn paint_vignette(painter: &Painter, full: Rect) {
    let bottom = Rect::from_min_max(
        egui::pos2(full.left(), full.bottom() - full.height() * 0.34),
        full.max,
    );
    art::gradient_vertical(painter, bottom, theme::ink(0), theme::ink(150));
    let left = Rect::from_min_max(
        full.min,
        egui::pos2(full.left() + full.width() * 0.30, full.bottom()),
    );
    art::gradient_quad(
        painter,
        left,
        theme::ink(90),
        theme::ink(0),
        theme::ink(90),
        theme::ink(0),
    );
}

/// Ombre/glow doux grâce au flou natif des rectangles d'epaint (`blur_width`).
fn paint_soft_shadow(
    painter: &Painter,
    rect: Rect,
    radius: CornerRadius,
    color: Color32,
    blur_width: f32,
) {
    painter.add(egui::Shape::Rect(
        egui::epaint::RectShape::filled(rect, radius, color).with_blur_width(blur_width),
    ));
}

fn pill_radius(height: f32) -> CornerRadius {
    CornerRadius::same((height * 0.5).round().clamp(0.0, 255.0) as u8)
}

fn ghost_pill_size(painter: &Painter, label: &str, size: f32) -> Vec2 {
    let s = text_size_font(painter, label, theme::font_semibold(size));
    Vec2::new(s.x + 30.0, s.y + 13.0)
}

fn paint_ghost_pill(painter: &Painter, rect: Rect, label: &str, size: f32, hovered: bool) {
    let radius = pill_radius(rect.height());
    let fill = if hovered {
        rgba(255, 255, 255, 46)
    } else {
        rgba(255, 255, 255, 20)
    };
    let border = if hovered {
        rgba(255, 255, 255, 120)
    } else {
        rgba(255, 255, 255, 44)
    };
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    // Arête éclairée : un reflet fin sous le bord supérieur.
    painter.hline(
        rect.x_range().shrink(rect.height() * 0.5),
        rect.top() + 1.0,
        Stroke::new(1.0, rgba(255, 255, 255, if hovered { 96 } else { 54 })),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::font_semibold(size),
        theme::text_primary(),
    );
}

fn primary_button_size(painter: &Painter, label: &str) -> Vec2 {
    let s = text_size_font(painter, label, theme::font_semibold(14.4));
    Vec2::new(s.x + 52.0, s.y + 18.0)
}

/// Bouton principal blanc (`btn-play-ps5`) : halo pulsé, reflet bleu qui balaie, texte sombre.
///
/// Le corps est un dégradé blanc nacré vers un bleu glacé ; le reflet est calculé dans le
/// dégradé lui-même, donc il épouse parfaitement la forme de la pilule (aucun débordement).
fn paint_primary_button(
    painter: &Painter,
    rect: Rect,
    label: &str,
    t: f32,
    ambient: bool,
    hovered: bool,
) {
    // `:hover` : scale 1.04 ; l'interaction reste sur le rectangle d'origine.
    let rect = if hovered {
        Rect::from_center_size(rect.center(), rect.size() * 1.04)
    } else {
        rect
    };
    let radius = pill_radius(rect.height());
    if ambient {
        let phase = (t / 2.8).fract();
        let spread = phase * 14.0;
        let alpha = ((1.0 - phase) * 0.34 * 255.0) as u8;
        painter.rect_stroke(
            rect.expand(spread),
            pill_radius(rect.height() + spread * 2.0),
            Stroke::new(1.5, rgba(255, 255, 255, alpha)),
            StrokeKind::Middle,
        );
    }
    // Halo blanc diffus + ombre de contact, renforcés au survol.
    let glow_color = if hovered {
        rgba(255, 255, 255, 84)
    } else {
        rgba(255, 255, 255, 46)
    };
    let glow_blur = if hovered { 30.0 } else { 24.0 };
    paint_soft_shadow(
        painter,
        rect.translate(Vec2::new(0.0, if hovered { 9.0 } else { 7.0 })),
        radius,
        glow_color,
        glow_blur,
    );
    paint_soft_shadow(
        painter,
        rect.translate(Vec2::new(0.0, 3.0)),
        radius,
        rgba(0, 0, 0, 70),
        8.0,
    );

    let phase = (t / 3.8).fract();
    let sweeping = phase <= 0.55;
    let q = (phase / 0.55).min(1.0) * 2.0 - 1.0;
    let band_center = rect.center().x + q * rect.width() * 0.95;
    let band_half = rect.width() * 0.35;
    let mid_y = rect.center().y;
    let top = rect.top();
    let height = rect.height().max(1.0);
    art::rounded_gradient(painter, rect, rect.height() * 0.5, 20, |pos| {
        let f = ((pos.y - top) / height).clamp(0.0, 1.0);
        let base = theme::mix(Color32::WHITE, rgba(212, 224, 245, 255), f);
        if !sweeping {
            return base;
        }
        // Bande inclinée à 45° : l'intensité retombe en douceur de part et d'autre.
        let d = ((pos.x + (pos.y - mid_y) - band_center).abs() / band_half).clamp(0.0, 1.0);
        let k = (1.0 - d) * (1.0 - d) * 0.30;
        theme::mix(base, rgba(59, 130, 246, 255), k)
    });

    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::font_semibold(14.4),
        theme::dark_text(),
    );
}

/// Pastille blanche de focus des menus PS5 (ligne active des réglages, options, tiroir).
fn paint_focus_pill(painter: &Painter, rect: Rect) {
    let radius = CornerRadius::same(12);
    paint_soft_shadow(
        painter,
        rect.expand(1.0),
        radius,
        rgba(255, 255, 255, 42),
        16.0,
    );
    painter.rect_filled(rect, radius, rgba(246, 248, 252, 243));
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, Color32::WHITE),
        StrokeKind::Inside,
    );
    painter.hline(
        rect.x_range().shrink(10.0),
        rect.top() + 1.0,
        Stroke::new(1.0, Color32::WHITE),
    );
}

/// Ligne focalisée des menus : pastille blanche façon PS5 (le texte passe en encre sombre).
fn paint_focus_row(painter: &Painter, rect: Rect) {
    paint_focus_pill(painter, rect);
}

/// Ligne de menu d'options PS5 : icône vectorielle à gauche, libellé, coche éventuelle à droite.
fn paint_ps5_menu_row(
    painter: &Painter,
    rect: Rect,
    glyph: Option<OptionGlyph>,
    label: &str,
    focused: bool,
    selected: bool,
    size: f32,
) {
    let text_color = if focused {
        theme::dark_text()
    } else {
        rgba(246, 248, 252, 240)
    };
    let icon_color = if focused {
        theme::dark_text()
    } else {
        rgba(246, 248, 252, 226)
    };
    if focused {
        paint_focus_pill(painter, rect);
    }
    let text_x = if let Some(glyph) = glyph {
        icons::paint_option_icon(
            painter,
            egui::pos2(rect.left() + 26.0, rect.center().y),
            22.0,
            glyph,
            icon_color,
        );
        rect.left() + 50.0
    } else {
        rect.left() + 18.0
    };
    painter.text(
        egui::pos2(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(size),
        text_color,
    );
    if selected {
        let check_color = if focused {
            theme::dark_text()
        } else {
            Color32::WHITE
        };
        icons::paint_check(
            painter,
            egui::pos2(rect.right() - 22.0, rect.center().y),
            check_color,
        );
    }
}

/// Carte de verre sombre des menus PS5 (options, réglages, centre de contrôle, tiroir) :
/// ombre en deux couches, reflet vertical, liseré et arête supérieure éclairée.
fn paint_ps5_panel(painter: &Painter, rect: Rect, radius: CornerRadius, alpha: f32) {
    let a = |v: f32| (v * alpha).round().clamp(0.0, 255.0) as u8;
    let shadow_radius = CornerRadius::same(radius.nw.saturating_add(4));
    paint_soft_shadow(
        painter,
        rect.translate(Vec2::new(0.0, 22.0)),
        shadow_radius,
        rgba(0, 0, 0, a(150.0)),
        46.0,
    );
    paint_soft_shadow(
        painter,
        rect.translate(Vec2::new(0.0, 4.0)),
        radius,
        rgba(0, 0, 0, a(90.0)),
        12.0,
    );
    painter.rect_filled(rect, radius, rgba(13, 17, 27, a(247.0)));
    art::rounded_gradient(painter, rect, radius.nw as f32, 16, |pos| {
        let f = ((pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
        if f < 0.42 {
            rgba(
                255,
                255,
                255,
                (14.0 * alpha * (1.0 - f / 0.42)).round().clamp(0.0, 255.0) as u8,
            )
        } else {
            rgba(255, 255, 255, 0)
        }
    });
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, rgba(255, 255, 255, a(44.0))),
        StrokeKind::Inside,
    );
    painter.hline(
        rect.x_range().shrink(18.0),
        rect.top() + 1.0,
        Stroke::new(1.0, rgba(255, 255, 255, a(70.0))),
    );
}

/// Tuile-application « Bibliothèque de jeux » : dégradé bleu et grille 3×3 blanche.
fn paint_library_app_tile(painter: &Painter, rect: Rect, radius: f32) {
    art::rounded_gradient(painter, rect, radius, 18, |pos| {
        let f = ((pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
        theme::mix(rgba(37, 99, 235, 255), rgba(7, 14, 32, 255), f)
    });
    let center = rect.center();
    let cell = rect.width() * 0.135;
    let gap = rect.width() * 0.062;
    let total = cell * 3.0 + gap * 2.0;
    let origin = center - Vec2::splat(total * 0.5);
    let cell_radius = CornerRadius::same((cell * 0.24).round().clamp(0.0, 255.0) as u8);
    for row in 0..3 {
        for col in 0..3 {
            let cell_rect = Rect::from_min_size(
                origin + Vec2::new(col as f32 * (cell + gap), row as f32 * (cell + gap)),
                Vec2::splat(cell),
            );
            painter.rect_filled(cell_rect, cell_radius, rgba(255, 255, 255, 236));
        }
    }
}

/// Cartouche plateforme de la tuile sélectionnée (façon badge « PS4 » de la bibliothèque PS5).
fn paint_platform_badge(painter: &Painter, tile: Rect, label: &str) {
    let font = theme::font_semibold(10.56);
    let text_w = text_size_font(painter, label, font.clone()).x;
    let badge = Rect::from_min_size(
        egui::pos2(tile.right() - text_w - 24.0, tile.bottom() - 28.0),
        Vec2::new(text_w + 14.0, 20.0),
    );
    painter.rect_filled(badge, CornerRadius::same(4), rgba(6, 8, 13, 224));
    painter.rect_stroke(
        badge,
        CornerRadius::same(4),
        Stroke::new(1.0, rgba(255, 255, 255, 160)),
        StrokeKind::Inside,
    );
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        Color32::WHITE,
    );
}

/// Pastille d'état « En cours » (jeu lancé) en haut à gauche d'une tuile.
fn paint_game_state_badge(painter: &Painter, tile: Rect, label: &str, color: Color32) {
    let font = theme::font_semibold(10.88);
    let text_w = text_size_font(painter, label, font.clone()).x;
    let badge = Rect::from_min_size(
        egui::pos2(tile.left() + 8.0, tile.top() + 8.0),
        Vec2::new(text_w + 26.0, 22.0),
    );
    painter.rect_filled(badge, pill_radius(22.0), rgba(6, 10, 18, 222));
    painter.rect_stroke(
        badge,
        pill_radius(22.0),
        Stroke::new(1.0, theme::with_opacity(color, 0.6)),
        StrokeKind::Inside,
    );
    painter.circle_filled(
        egui::pos2(badge.left() + 11.0, badge.center().y),
        3.4,
        color,
    );
    painter.text(
        egui::pos2(badge.left() + 19.0, badge.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        Color32::WHITE,
    );
}

/// Repères manette alignés à droite (`bottom-hints` / `ps5-settings-hints`).
fn draw_hints(
    painter: &Painter,
    right_x: f32,
    center_y: f32,
    hints: &[(PsGlyph, &str)],
    ambient: bool,
    t: f32,
) {
    let label_size = 12.48;
    let chip = 20.0;
    let inner_gap = 6.0;
    let gap = 15.0;
    let widths: Vec<f32> = hints
        .iter()
        .map(|(_, label)| chip + inner_gap + text_size(painter, label, label_size).x)
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + gap * (hints.len().saturating_sub(1)) as f32;
    let mut x = right_x - total;
    for (index, ((glyph, label), width)) in hints.iter().zip(widths.iter()).enumerate() {
        let intensity = if ambient {
            let phase = t / 3.0 * TAU - index as f32 * 0.9;
            (phase.sin() * 0.5 + 0.5).clamp(0.0, 1.0)
        } else {
            0.0
        };
        icons::paint_ps_chip(
            painter,
            egui::pos2(x + chip * 0.5, center_y),
            chip,
            *glyph,
            if ambient { Some(intensity) } else { None },
        );
        painter.text(
            egui::pos2(x + chip + inner_gap, center_y),
            Align2::LEFT_CENTER,
            *label,
            FontId::proportional(label_size),
            theme::text_secondary(),
        );
        x += width + gap;
    }
}

impl ConsoleScreen {
    /// Dessine l'interface. Repaint uniquement pendant les transitions ou l'ambiance (20 Hz).
    pub fn ui(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.state.clock = clock_local();
        self.media.poll(ctx);

        if self.state.status != self.last_status {
            self.last_status = self.state.status.clone();
            if !self.state.status.is_empty()
                && !matches!(self.state.layer, Layer::Boot | Layer::Welcome)
            {
                self.toast_text = self.state.status.clone();
                self.toast_until = Some(now + Duration::from_millis(2400));
            }
        }

        // Précharge le héros et les premières icônes pendant l'écran de démarrage : l'animation
        // de bienvenue démarre ainsi avec les vraies images déjà décodées, sans apparition tardive.
        if matches!(self.state.layer, Layer::Boot | Layer::Welcome) {
            if let Some(path) = self.current_media().hero {
                let _ = self.media.hero(ctx, path);
            }
            let icons: Vec<Option<&'static str>> = if self.state.tab == Tab::Media {
                MEDIA.iter().take(5).map(|m| m.media.icon).collect()
            } else {
                GAMES.iter().take(5).map(|g| g.media.icon).collect()
            };
            for icon in icons.into_iter().flatten() {
                let _ = self.media.icon(ctx, icon);
            }
        }

        if self.state.layer == Layer::Boot && !self.hold_boot {
            if let Some(started) = self.boot_started {
                if now.saturating_duration_since(started) >= Duration::from_millis(2200) {
                    self.finish_boot(now);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if self.state.layer == Layer::Welcome {
            if let Some(started) = self.welcome_started {
                if now.saturating_duration_since(started)
                    >= Duration::from_secs_f32(WELCOME_ENTER_SECS)
                {
                    self.finish_welcome(now);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        let installing = self.tick_install(now);
        if self.state.layer == Layer::Closing {
            if self.closing_progress(now) >= 1.0 {
                self.finish_closing(now);
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
        let closing = self.state.layer == Layer::Closing;
        let standby_fading = self.standby_started.is_some_and(|started| {
            now.saturating_duration_since(started) < Duration::from_millis(500)
        });
        let mut animating = self.scroll.is_running(now)
            || self.veil.is_running(now)
            || self.boot.is_running(now)
            || self.hero_fade.is_running(now)
            || installing
            || closing
            || standby_fading;
        for started in [self.control_started, self.drawer_started]
            .into_iter()
            .flatten()
        {
            if now.saturating_duration_since(started) < Duration::from_millis(420) {
                animating = true;
            }
        }
        if self.state.layer == Layer::Launch {
            if let Some(started) = self.launch_started {
                if now.saturating_duration_since(started) < Duration::from_millis(1350) {
                    animating = true;
                }
            }
        }
        if let Some(until) = self.toast_until {
            if now < until + Duration::from_millis(260) {
                animating = true;
            } else {
                self.toast_until = None;
            }
        }
        if animating {
            ctx.request_repaint();
        }
        if self.state.ambient
            && !matches!(
                self.state.layer,
                Layer::Boot | Layer::Welcome | Layer::Standby
            )
        {
            ctx.request_repaint_after(Duration::from_millis(50));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::bg_base()))
            .show(ctx, |ui| {
                self.draw(ui, now);
            });
    }

    /// Jeu dont le héros sert de fond : sélection de la bibliothèque ou jeu en cours de fermeture.
    fn game_for_media(&self) -> Option<usize> {
        match self.state.layer {
            Layer::Library => Some(self.state.library_index.min(GAMES.len() - 1)),
            Layer::Closing => self.closing_game.map(|index| index.min(GAMES.len() - 1)),
            _ => None,
        }
    }

    fn current_art(&self) -> crate::model::ArtStyle {
        if let Some(index) = self.game_for_media() {
            return GAMES[index].art;
        }
        match self.state.tab {
            Tab::Media => MEDIA[self.state.media_index.min(MEDIA.len() - 1)].art,
            Tab::Settings => SETTINGS_ART,
            _ => GAMES[self.state.game_index.min(GAMES.len() - 1)].art,
        }
    }

    fn current_media(&self) -> MediaImages {
        if let Some(index) = self.game_for_media() {
            return GAMES[index].media;
        }
        match self.state.tab {
            Tab::Media => MEDIA[self.state.media_index.min(MEDIA.len() - 1)].media,
            Tab::Settings => MediaImages::new(None, Some(SETTINGS_HERO), None),
            _ => GAMES[self.state.game_index.min(GAMES.len() - 1)].media,
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui, now: Instant) {
        let full = ui.max_rect();
        let t = wall_secs();
        if self.state.layer == Layer::Standby {
            let painter = ui.painter().clone();
            self.paint_standby(&painter, full, now);
            return;
        }
        if self.state.layer == Layer::Boot {
            let painter = ui.painter().clone();
            self.paint_boot(&painter, full, now);
            return;
        }
        if self.state.layer == Layer::Launch {
            let painter = ui.painter().clone();
            self.paint_launch(ui, &painter, full, now, t);
            return;
        }
        if self.state.layer == Layer::Closing {
            let painter = ui.painter().clone();
            self.paint_closing(ui, &painter, full, now, t);
            return;
        }
        let dim = matches!(self.state.tab, Tab::Settings) || self.state.layer == Layer::Library;
        let style = self.current_art();
        let phase = if self.state.ambient {
            (t * 0.35).sin() * 1.4
        } else {
            0.0
        };
        let painter = ui.painter().clone();
        self.paint_background(ui.ctx(), &painter, full, now, style, phase, dim);
        media::paint_top_scrim(&painter, full);
        if self.state.layer == Layer::Library {
            // Application plein écran : le voile sombre détache la grille du héros.
            painter.rect_filled(full, CornerRadius::ZERO, rgba(4, 6, 11, 148));
            paint_vignette(&painter, full);
            self.paint_library(ui, &painter, full, now, t);
            self.paint_veil(&painter, full, now);
            self.paint_toast(&painter, full, now);
            return;
        }
        paint_vignette(&painter, full);

        let receded = matches!(self.state.layer, Layer::Drawer | Layer::Control);
        if self.state.layer == Layer::Welcome {
            self.paint_welcome_shell(ui, full, now, t);
        } else if receded {
            // `#app-shell.receded` : l'interface passe derrière (scale 0.972, brightness 0.75,
            // flou). Le fond reste fixe ; seuls les tracés de la coque sont transformés/assombris.
            let w = full.width();
            let h = full.height();
            let scale = 0.972;
            let tf = egui::emath::TSTransform::new(
                Vec2::new(w * (1.0 - scale) * 0.5, h * (1.0 - scale) * 0.5),
                scale,
            );
            let layer_id = ui.layer_id();
            let start = ui.ctx().graphics(|g| {
                g.get(layer_id)
                    .map_or(egui::layers::ShapeIdx(0), |l| l.next_idx())
            });
            let _ = ui.with_visual_transform(tf, |ui| {
                // `#app-shell.receded { pointer-events: none; }` : la coque ne doit plus réagir
                // aux clics/survols pendant que le tiroir ou le centre de contrôle est ouvert.
                // On désactive les interactions sans appliquer l'alpha « disabled » d'egui.
                ui.scope_builder(egui::UiBuilder::new().disabled(), |ui| {
                    ui.set_opacity(1.0);
                    self.paint_shell(ui, full, now, t);
                });
            });
            let end = ui
                .ctx()
                .graphics(|g| g.get(layer_id).map_or(start, |l| l.next_idx()));
            ui.ctx().graphics_mut(|g| {
                if let Some(list) = g.get_mut(layer_id) {
                    for index in start.0..end.0 {
                        list.mutate_shape(egui::layers::ShapeIdx(index), |clipped| {
                            egui::epaint::shape_transform::adjust_colors(
                                &mut clipped.shape,
                                |color| {
                                    *color = Color32::from_rgba_premultiplied(
                                        (color.r() as f32 * 0.75).round() as u8,
                                        (color.g() as f32 * 0.75).round() as u8,
                                        (color.b() as f32 * 0.75).round() as u8,
                                        color.a(),
                                    );
                                },
                            );
                        });
                    }
                }
            });
        } else {
            self.paint_shell(ui, full, now, t);
        }

        let painter = ui.painter().clone();
        if self.state.layer == Layer::Control {
            self.paint_control(ui, &painter, full, now, t);
        }
        if self.state.layer == Layer::Drawer {
            self.paint_drawer(ui, &painter, full, now, t);
        }
        self.paint_veil(&painter, full, now);
        self.paint_toast(&painter, full, now);
    }

    /// Entrée de bienvenue : toute la coque (barre, textes, carrousel) glisse depuis le
    /// bas-droite avec une légère mise à l'échelle, en fondu, puis se pose à sa place.
    fn paint_welcome_shell(&mut self, ui: &mut egui::Ui, full: Rect, now: Instant, t: f32) {
        let progress = self.welcome_progress(now).unwrap_or(1.0);
        let eased = ease_out_cubic(progress);
        let alpha = (progress / 0.45).clamp(0.0, 1.0);
        let scale = 0.90 + 0.10 * eased;
        let cx = full.center().x;
        let cy = full.center().y;
        let translation = Vec2::new(
            cx * (1.0 - scale) + full.width() * 0.16 * (1.0 - eased),
            cy * (1.0 - scale) + full.height() * 0.24 * (1.0 - eased),
        );
        let tf = egui::emath::TSTransform::new(translation, scale);
        let _ = ui.with_visual_transform(tf, |ui| {
            ui.scope_builder(egui::UiBuilder::new().disabled(), |ui| {
                ui.set_opacity(alpha);
                self.paint_shell(ui, full, now, t);
            });
        });
    }

    fn paint_shell(&mut self, ui: &mut egui::Ui, full: Rect, now: Instant, t: f32) {
        let painter = ui.painter().clone();
        self.paint_top_bar(ui, &painter, full, now, t);
        match self.state.tab {
            Tab::Games => self.paint_carousel(ui, &painter, full, now, t, true),
            Tab::Media => self.paint_carousel(ui, &painter, full, now, t, false),
            Tab::Settings => self.paint_settings(ui, &painter, full, now, t),
        }
    }

    fn paint_top_bar(
        &mut self,
        ui: &mut egui::Ui,
        painter: &Painter,
        full: Rect,
        now: Instant,
        _t: f32,
    ) {
        let w = full.width();
        let ex = edge_x(w);
        let mid_y = 74.0 * 0.5;

        let mut clicked_tab: Option<Tab> = None;

        // Navigation gauche
        let mut x = ex;
        let tab_size = 16.96;
        for tab in Tab::ALL {
            let active = self.state.tab == tab;
            // Mesure en semi-gras pour les deux états : la barre ne « saute » pas au changement d'onglet.
            let sz = text_size_font(painter, tab.label(), theme::font_semibold(tab_size));
            let rect = Rect::from_min_size(
                egui::pos2(x, mid_y - sz.y * 0.5 - 8.0),
                Vec2::new(sz.x + 4.0, sz.y + 16.0),
            );
            let color = if active {
                Color32::WHITE
            } else {
                theme::text_secondary()
            };
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                tab.label(),
                if active {
                    theme::font_semibold(tab_size)
                } else {
                    FontId::proportional(tab_size)
                },
                color,
            );
            if active {
                let line = Rect::from_min_size(
                    egui::pos2(rect.left() + 2.0, rect.bottom() + 1.0),
                    Vec2::new(sz.x, 2.0),
                );
                // Lueur froide diffuse sous le soulignement, puis trait blanc → cyan.
                paint_soft_shadow(
                    painter,
                    line.expand2(Vec2::new(6.0, 3.0)),
                    CornerRadius::same(4),
                    rgba(120, 200, 255, 70),
                    14.0,
                );
                art::gradient_quad(
                    painter,
                    line,
                    Color32::WHITE,
                    theme::ps_cyan(),
                    Color32::WHITE,
                    theme::ps_cyan(),
                );
            } else {
                let response =
                    ui.interact(rect, ui.id().with(("zos-tab", tab.label())), Sense::click());
                if response.hovered() {
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        tab.label(),
                        FontId::proportional(tab_size),
                        theme::text_primary(),
                    );
                    painter.hline(
                        rect.x_range().shrink(2.0),
                        rect.bottom() + 1.0,
                        Stroke::new(1.0, rgba(255, 255, 255, 140)),
                    );
                }
                if response.clicked() {
                    clicked_tab = Some(tab);
                }
            }
            x = rect.right() + 30.0;
        }

        // Statut droit
        let mut rx = w - ex;
        let clock_rect = painter.text(
            egui::pos2(rx, mid_y),
            Align2::RIGHT_CENTER,
            &self.state.clock,
            theme::font_semibold(16.64),
            theme::text_primary(),
        );
        rx = clock_rect.left() - 14.0;
        let settings_rect = Rect::from_center_size(egui::pos2(rx - 16.0, mid_y), Vec2::splat(32.0));
        let settings_response = ui.interact(
            settings_rect,
            ui.id().with("zos-settings-shortcut"),
            Sense::click(),
        );
        let gear_fill = if settings_response.hovered() {
            rgba(255, 255, 255, 28)
        } else {
            rgba(255, 255, 255, 12)
        };
        painter.circle_filled(settings_rect.center(), 16.0, gear_fill);
        painter.circle_stroke(
            settings_rect.center(),
            15.5,
            Stroke::new(
                1.0,
                rgba(
                    255,
                    255,
                    255,
                    if settings_response.hovered() { 96 } else { 36 },
                ),
            ),
        );
        icons::paint_section_icon(
            painter,
            Rect::from_center_size(settings_rect.center(), Vec2::splat(18.0)),
            5,
        );
        if settings_response.clicked() {
            clicked_tab = Some(Tab::Settings);
        }

        if let Some(tab) = clicked_tab {
            self.switch_tab(tab, now);
        }
    }

    fn paint_boot(&mut self, painter: &Painter, full: Rect, now: Instant) {
        painter.rect_filled(full, CornerRadius::ZERO, Color32::from_rgb(2, 3, 8));
        art::radial_fan(
            painter,
            full.center(),
            full.height() * 0.75,
            rgba(56, 90, 180, 26),
            rgba(2, 3, 8, 0),
        );
        let elapsed = self
            .boot_started
            .map(|started| now.saturating_duration_since(started).as_secs_f32())
            .unwrap_or(2.2);

        // `#boot-canvas` : trois sinusoïdes animées (or pour la première, cyan pour les autres)
        // et 64 étincelles ascendantes, peintes sous le logo.
        let w = full.width();
        let h = full.height();
        for wave in 0..3 {
            let fw = wave as f32;
            let color = if wave == 0 {
                rgba(245, 208, 118, 77)
            } else {
                rgba(56, 189, 248, 61)
            };
            let mut points = Vec::new();
            let mut x = 0.0;
            while x <= w {
                let y = full.top()
                    + h * 0.52
                    + (x * 0.004 + elapsed * 2.2 + fw).sin() * (40.0 + fw * 18.0);
                points.push(egui::pos2(full.left() + x, y));
                x += 24.0;
            }
            painter.add(egui::Shape::line(points, Stroke::new(2.2, color)));
        }
        let mut seed = 0x5EED_9E37u32;
        let cycle = h + 20.0;
        for _ in 0..64 {
            let sx = boot_rand(&mut seed) * w;
            let y0 = h + boot_rand(&mut seed) * 180.0;
            let r = 0.8 + boot_rand(&mut seed) * 2.1;
            let vy = 0.7 + boot_rand(&mut seed) * 1.4;
            let a = 0.25 + boot_rand(&mut seed) * 0.65;
            let travel = vy * 60.0 * elapsed;
            let mut y = y0 - travel;
            if y < -10.0 {
                y = h + 10.0 - ((-10.0 - y) % cycle);
            }
            painter.circle_filled(
                egui::pos2(full.left() + sx, full.top() + y),
                r,
                rgba(255, 232, 175, (a * 255.0).round() as u8),
            );
        }

        let prog = (elapsed / 1.5).clamp(0.0, 1.0);
        let (scale, alpha) = if prog < 0.45 {
            let q = prog / 0.45;
            (0.93 + 0.07 * q, q)
        } else {
            let q = (prog - 0.45) / 0.55;
            (1.0 + 0.02 * q, 1.0)
        };
        let base_size = (full.width() * 0.04).clamp(33.6, 52.8);
        let spacing = base_size * 0.4;
        let chars: Vec<char> = "Z-G OS".chars().collect();
        let widths: Vec<f32> = chars
            .iter()
            .map(|c| text_size_font(painter, &c.to_string(), theme::font_light(base_size)).x)
            .collect();
        let total: f32 =
            widths.iter().sum::<f32>() + spacing * (chars.len().saturating_sub(1)) as f32;
        let center = full.center();
        let mut x = center.x - total * scale * 0.5;
        let alpha8 = (alpha * 255.0).clamp(0.0, 255.0) as u8;
        let last = chars.len().saturating_sub(1).max(1) as f32;
        let end_blue = theme::color("#93c5fd");
        for (i, ch) in chars.iter().enumerate() {
            let f = i as f32 / last;
            // `linear-gradient(120deg, #ffffff 20%, #f5d076 55%, #93c5fd 90%)`.
            let color = if f <= 0.20 {
                Color32::WHITE
            } else if f <= 0.55 {
                theme::mix(Color32::WHITE, theme::ps_gold(), (f - 0.20) / 0.35)
            } else if f <= 0.90 {
                theme::mix(theme::ps_gold(), end_blue, (f - 0.55) / 0.35)
            } else {
                end_blue
            };
            let c = rgba(color.r(), color.g(), color.b(), alpha8);
            let width = widths[i] * scale;
            painter.text(
                egui::pos2(x + width * 0.5, center.y),
                Align2::CENTER_CENTER,
                ch.to_string(),
                theme::font_light(base_size * scale),
                c,
            );
            x += width + spacing * scale;
        }
        let line_p = (elapsed / 1.8).clamp(0.0, 1.0);
        if line_p > 0.0 {
            let len = total * line_p;
            let line_y = center.y + base_size * 0.5 + 18.0;
            let left = center.x - len * 0.5;
            let right = center.x + len * 0.5;
            let alpha_line = (line_p * 0.8 * 255.0) as u8;
            let white = rgba(255, 255, 255, alpha_line);
            let clear = rgba(255, 255, 255, 0);
            art::gradient_quad(
                painter,
                Rect::from_min_max(
                    egui::pos2(left, line_y - 0.5),
                    egui::pos2(center.x, line_y + 0.5),
                ),
                clear,
                white,
                clear,
                white,
            );
            art::gradient_quad(
                painter,
                Rect::from_min_max(
                    egui::pos2(center.x, line_y - 0.5),
                    egui::pos2(right, line_y + 0.5),
                ),
                white,
                clear,
                white,
                clear,
            );
        }
    }

    fn paint_veil(&self, painter: &Painter, full: Rect, now: Instant) {
        let progress = self.veil.value(now).clamp(0.0, 1.0);
        if progress <= 0.0 || progress >= 1.0 {
            return;
        }
        let env = if progress < 0.35 {
            progress / 0.35
        } else {
            (1.0 - progress) / 0.65
        }
        .clamp(0.0, 1.0);
        let w = full.width();
        let h = full.height();
        let cx = if self.veil_dir > 0.0 {
            full.left() + w * (-0.15 + 1.3 * progress)
        } else {
            full.left() + w * (1.15 - 1.3 * progress)
        };
        let skew = h * 0.20;
        let layers = [
            (rgba(255, 255, 255, (0.11 * 255.0 * env) as u8), w * 0.34),
            (rgba(186, 224, 255, (0.22 * 255.0 * env) as u8), w * 0.16),
            (rgba(245, 208, 118, (0.10 * 255.0 * env) as u8), w * 0.07),
        ];
        for (color, half) in layers {
            let pts = vec![
                egui::pos2(cx - half + skew, full.top()),
                egui::pos2(cx + half + skew, full.top()),
                egui::pos2(cx + half - skew, full.bottom()),
                egui::pos2(cx - half - skew, full.bottom()),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
    }

    fn paint_toast(&mut self, painter: &Painter, full: Rect, now: Instant) {
        let Some(until) = self.toast_until else {
            return;
        };
        let remaining = until.saturating_duration_since(now).as_secs_f32();
        if remaining <= 0.0 && now.saturating_duration_since(until) > Duration::from_millis(260) {
            self.toast_until = None;
            return;
        }
        let alpha = (remaining / 0.25).clamp(0.0, 1.0);
        let font = theme::font_semibold(14.4);
        let text = self.toast_text.clone();
        let sz = text_size_font(painter, &text, font.clone());
        let pad_x = 22.0;
        let dot_gap = 18.0;
        let width = sz.x + pad_x * 2.0 + dot_gap;
        let height = sz.y + 24.0;
        let ex = edge_x(full.width());
        let top = full.top() + 86.0 + (1.0 - alpha) * -8.0;
        let rect = Rect::from_min_size(
            egui::pos2(full.right() - ex - width, top),
            Vec2::new(width, height),
        );
        let radius = pill_radius(height);
        paint_soft_shadow(
            painter,
            rect.translate(Vec2::new(0.0, 8.0)),
            radius,
            rgba(0, 0, 0, (130.0 * alpha) as u8),
            24.0,
        );
        painter.rect_filled(rect, radius, rgba(14, 19, 30, (0.95 * 255.0 * alpha) as u8));
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, rgba(255, 255, 255, (42.0 * alpha) as u8)),
            StrokeKind::Inside,
        );
        painter.hline(
            rect.x_range().shrink(height * 0.5),
            rect.top() + 1.0,
            Stroke::new(1.0, rgba(255, 255, 255, (60.0 * alpha) as u8)),
        );
        // Pastille d'état : un point cyan et son halo, avant le message.
        let cyan = theme::ps_cyan();
        let dot = egui::pos2(rect.left() + pad_x + 3.0, rect.center().y);
        painter.circle_filled(
            dot,
            7.0,
            rgba(cyan.r(), cyan.g(), cyan.b(), (44.0 * alpha) as u8),
        );
        painter.circle_filled(
            dot,
            3.5,
            rgba(cyan.r(), cyan.g(), cyan.b(), (255.0 * alpha) as u8),
        );
        painter.text(
            egui::pos2(rect.left() + pad_x + dot_gap, rect.center().y),
            Align2::LEFT_CENTER,
            text,
            font,
            rgba(255, 255, 255, (255.0 * alpha) as u8),
        );
    }
}

fn push_meta(painter: &Painter, x: &mut f32, y: f32, text: &str, color: Color32, size: f32) {
    let rect = painter.text(
        egui::pos2(*x, y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(size),
        color,
    );
    *x = rect.right() + 12.0;
}

/// Pastille d'état : point lumineux + libellé en semi-gras, teintée de la couleur d'état.
fn push_status(painter: &Painter, x: &mut f32, cy: f32, text: &str, color: Color32, size: f32) {
    let galley = painter.layout_no_wrap(text.to_owned(), theme::font_semibold(size), color);
    let gsize = galley.size();
    let pad_x = 11.0;
    let dot = 6.0;
    let dot_gap = 7.0;
    let height = gsize.y + 6.0;
    let width = pad_x + dot + dot_gap + gsize.x + pad_x;
    let rect = Rect::from_min_size(egui::pos2(*x, cy - height * 0.5), Vec2::new(width, height));
    let radius = pill_radius(height);
    painter.rect_filled(rect, radius, rgba(color.r(), color.g(), color.b(), 30));
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, rgba(color.r(), color.g(), color.b(), 96)),
        StrokeKind::Inside,
    );
    let center = egui::pos2(rect.left() + pad_x + dot * 0.5, cy);
    painter.circle_filled(
        center,
        dot * 0.5 + 3.0,
        rgba(color.r(), color.g(), color.b(), 44),
    );
    painter.circle_filled(center, dot * 0.5, color);
    painter.galley(
        egui::pos2(rect.left() + pad_x + dot + dot_gap, cy - gsize.y * 0.5),
        galley,
        color,
    );
    *x = rect.right() + 14.0;
}

/// Séparateur vertical fin entre deux informations de la rangée de méta.
fn push_sep(painter: &Painter, x: &mut f32, cy: f32, size: f32) {
    painter.line_segment(
        [
            egui::pos2(*x, cy - size * 0.55),
            egui::pos2(*x, cy + size * 0.55),
        ],
        Stroke::new(1.0, rgba(255, 255, 255, 64)),
    );
    *x += 13.0;
}

struct CarouselEntry {
    art: crate::model::ArtStyle,
    mono: &'static str,
    tag: &'static str,
    installed: Option<bool>,
    title: &'static str,
    runner: &'static str,
    hours: &'static str,
    icon: Option<&'static str>,
    logo: Option<&'static str>,
    /// Tuile-application « Bibliothèque de jeux » (dernière entrée de l'accueil Jeux).
    app: bool,
}

impl ConsoleScreen {
    fn select_carousel(&mut self, games: bool, target: usize, virtual_target: isize, now: Instant) {
        if games {
            let previous_position = self.carousel_position;
            if target == GAMES.len() {
                if self.carousel_position == virtual_target {
                    self.open_library(now);
                    return;
                }
                self.carousel_position = virtual_target;
                self.state.library_app_focus = true;
                self.scroll
                    .to(carousel_scroll_target(self.carousel_position), now);
                self.start_veil(now, (virtual_target - previous_position) as f32);
                self.audio.play(Sfx::FocusMove);
                return;
            }
            let current = self.state.game_index;
            if target == current && !self.state.library_app_focus {
                self.launch_current(now);
                return;
            }
            let previous_hero = self.current_media().hero;
            self.state.library_app_focus = false;
            self.state.game_index = target;
            self.carousel_position = virtual_target;
            self.begin_hero_transition(previous_hero, now);
            self.scroll
                .to(carousel_scroll_target(self.carousel_position), now);
            self.start_veil(now, (virtual_target - previous_position) as f32);
            self.audio.play(Sfx::FocusMove);
            return;
        }
        let current = self.state.media_index;
        if target == current {
            self.launch_current(now);
            return;
        }
        let previous_hero = self.current_media().hero;
        self.state.media_index = target;
        let previous_position = self.carousel_position;
        self.carousel_position = virtual_target;
        self.begin_hero_transition(previous_hero, now);
        self.scroll
            .to(carousel_scroll_target(self.carousel_position), now);
        self.start_veil(now, (virtual_target - previous_position) as f32);
        self.audio.play(Sfx::FocusMove);
    }

    fn paint_carousel(
        &mut self,
        ui: &mut egui::Ui,
        painter: &Painter,
        full: Rect,
        now: Instant,
        t: f32,
        games: bool,
    ) {
        let w = full.width();
        let h = full.height();
        let ex = edge_x(w);
        let eb = edge_bottom(h);

        let entries: Vec<CarouselEntry> = if games {
            let mut list: Vec<CarouselEntry> = GAMES
                .iter()
                .enumerate()
                .map(|(index, g)| CarouselEntry {
                    art: g.art,
                    mono: g.mono,
                    tag: g.tag,
                    installed: Some(self.game_installed(index)),
                    title: g.title,
                    runner: g.runner,
                    hours: g.hours,
                    icon: g.media.icon,
                    logo: g.media.logo,
                    app: false,
                })
                .collect();
            // L'application « Bibliothèque de jeux » clôt la rangée de l'accueil.
            list.push(CarouselEntry {
                art: crate::model::ArtStyle {
                    c1: "#0c1b33",
                    c2: "#1b3f73",
                    c3: "#081120",
                    accent: "#38bdf8",
                    seed: 4.2,
                },
                mono: "LIB",
                tag: "Application",
                installed: None,
                title: "Bibliothèque de jeux",
                runner: "Application",
                hours: "",
                icon: None,
                logo: None,
                app: true,
            });
            list
        } else {
            MEDIA
                .iter()
                .map(|m| CarouselEntry {
                    art: m.art,
                    mono: m.mono,
                    tag: m.tag,
                    installed: None,
                    title: m.title,
                    runner: m.runner,
                    hours: "",
                    icon: m.media.icon,
                    logo: m.media.logo,
                    app: false,
                })
                .collect()
        };
        if entries.is_empty() {
            return;
        }

        let active = if games {
            self.carousel_position.rem_euclid(entries.len() as isize) as usize
        } else {
            self.state.media_index.min(MEDIA.len() - 1)
        };
        let active_is_app = games && active == GAMES.len();

        let hints: &[(PsGlyph, &str)] = if games {
            if active_is_app {
                &[(PsGlyph::Cross, "Ouvrir"), (PsGlyph::Triangle, "Contrôle")]
            } else {
                &[
                    (PsGlyph::Cross, "Jouer"),
                    (PsGlyph::Square, "Options"),
                    (PsGlyph::Triangle, "Contrôle"),
                ]
            }
        } else {
            &[(PsGlyph::Cross, "Ouvrir"), (PsGlyph::Triangle, "Contrôle")]
        };
        let hint_label = 12.48;
        let chip = 20.0;
        let inner_gap = 6.0;
        let hint_gap = 15.0;
        let hint_widths: Vec<f32> = hints
            .iter()
            .map(|(_, label)| chip + inner_gap + text_size(painter, label, hint_label).x)
            .collect();
        let hints_total: f32 =
            hint_widths.iter().sum::<f32>() + hint_gap * (hints.len().saturating_sub(1)) as f32;
        let hints_left = w - ex - hints_total;
        let main_right = (hints_left - 24.0).max(ex + 220.0);

        let small = (w * 0.09).min(120.0);
        let active_px = small * 2.0;
        let gap = 14.0;
        let hero_indent = small + gap;
        let offset = self.scroll.value(now);
        let step = small + gap;
        let first_virtual = (offset.floor() as isize).saturating_sub(3);
        let visible_slots = (((main_right - ex) / step).ceil() as isize + 8).max(1);

        let tiles_bottom = h - eb - 6.0;
        let viewport_top = tiles_bottom - active_px - 12.0;
        let hero_bottom = viewport_top - 14.0;
        let title_size = (w * 0.019).clamp(20.8, 28.0);
        let meta_size = 13.12;
        let btn_size = 13.76;
        let title_font = theme::font_semibold(title_size);
        let title_h = text_size_font(painter, "Ag", title_font.clone()).y;
        // +6 px : la pastille d'état est plus haute que le texte seul.
        let meta_h = text_size(painter, "Ag", meta_size).y + 6.0;
        let actions_h = text_size(painter, "Jouer", btn_size).y + 14.0;
        let hero_top = hero_bottom - (title_h + 4.0 + meta_h + 10.0 + actions_h);
        let hero_x = ex + hero_indent;

        let entry = &entries[active];
        if let Some(logo) = entry.logo.and_then(|path| self.media.logo(ui.ctx(), path)) {
            let logo_area = Rect::from_min_size(
                egui::pos2(hero_x + 2.0, hero_top - 2.0),
                Vec2::new((main_right - hero_x).min(420.0), title_h * 1.45),
            );
            media::paint_logo_fit(painter, logo_area, &logo);
        } else {
            // Ombre en trois couches décalées : le titre se détache de tous les héros.
            for (dy, alpha) in [(6.0, 40u8), (3.0, 90), (1.5, 150)] {
                painter.text(
                    egui::pos2(hero_x, hero_top + dy),
                    Align2::LEFT_TOP,
                    entry.title,
                    title_font.clone(),
                    rgba(0, 0, 0, alpha),
                );
            }
            painter.text(
                egui::pos2(hero_x, hero_top),
                Align2::LEFT_TOP,
                entry.title,
                title_font.clone(),
                Color32::WHITE,
            );
        }

        let meta_y = hero_top + title_h + 4.0 + meta_h * 0.5;
        let mut mx = hero_x;
        if entry.app {
            let installed_count = (0..GAMES.len())
                .filter(|index| self.game_installed(*index))
                .count();
            push_status(
                painter,
                &mut mx,
                meta_y,
                "Application",
                theme::ps_cyan(),
                meta_size,
            );
            push_sep(painter, &mut mx, meta_y, meta_size);
            push_meta(
                painter,
                &mut mx,
                meta_y,
                &format!("{} jeux", GAMES.len()),
                theme::text_secondary(),
                meta_size,
            );
            push_sep(painter, &mut mx, meta_y, meta_size);
            push_meta(
                painter,
                &mut mx,
                meta_y,
                &format!("{installed_count} installés"),
                theme::text_secondary(),
                meta_size,
            );
        } else if games {
            let installed = entry.installed.unwrap_or(false);
            push_status(
                painter,
                &mut mx,
                meta_y,
                if installed {
                    "Installé"
                } else {
                    "Non installé"
                },
                if installed {
                    theme::success()
                } else {
                    theme::ps_gold()
                },
                meta_size,
            );
            push_sep(painter, &mut mx, meta_y, meta_size);
            push_meta(
                painter,
                &mut mx,
                meta_y,
                entry.runner,
                theme::text_secondary(),
                meta_size,
            );
            push_sep(painter, &mut mx, meta_y, meta_size);
            let hours = format!("{} jouées", entry.hours);
            push_meta(
                painter,
                &mut mx,
                meta_y,
                &hours,
                theme::text_secondary(),
                meta_size,
            );
        } else {
            push_status(
                painter,
                &mut mx,
                meta_y,
                "Disponible",
                theme::success(),
                meta_size,
            );
            push_sep(painter, &mut mx, meta_y, meta_size);
            push_meta(
                painter,
                &mut mx,
                meta_y,
                entry.tag,
                theme::text_secondary(),
                meta_size,
            );
        }

        let actions_top = hero_top + title_h + 4.0 + meta_h + 10.0;
        let actions_cy = actions_top + actions_h * 0.5;
        let primary_label = if entry.app {
            "Ouvrir"
        } else if games {
            if entry.installed.unwrap_or(false) {
                "Jouer"
            } else {
                "Installer"
            }
        } else {
            "Ouvrir"
        };
        let primary_size = primary_button_size(painter, primary_label);
        let primary_rect = Rect::from_min_size(
            egui::pos2(hero_x, actions_cy - primary_size.y * 0.5),
            primary_size,
        );
        let primary_resp = ui.interact(primary_rect, ui.id().with("zos-primary"), Sense::click());
        paint_primary_button(
            painter,
            primary_rect,
            primary_label,
            t,
            self.state.ambient,
            primary_resp.hovered(),
        );
        let clicked_primary = primary_resp.clicked();
        let mut clicked_details = false;
        if games && !entry.app {
            let details = ghost_pill_size(painter, "Options Lutris", 12.8);
            let rect = Rect::from_min_size(
                egui::pos2(primary_rect.right() + 10.0, actions_cy - details.y * 0.5),
                details,
            );
            let response = ui.interact(rect, ui.id().with("zos-details"), Sense::click());
            paint_ghost_pill(painter, rect, "Options Lutris", 12.8, response.hovered());
            clicked_details = response.clicked();
        }

        let view = Rect::from_min_max(egui::pos2(ex, viewport_top), egui::pos2(main_right, h - eb));
        let vp = painter.with_clip_rect(view);
        let bob = if self.state.ambient {
            2.5 * (t * TAU / 5.0).sin() + 4.5
        } else {
            4.5
        };
        // Peintre des ombres et halos : déborde du viewport pour que le flou ne soit jamais
        // coupé net (le contenu des tuiles, lui, reste découpé par `vp`).
        let glow = painter.with_clip_rect(Rect::from_min_max(
            egui::pos2(ex - 28.0, viewport_top - 20.0),
            egui::pos2(main_right + 28.0, full.bottom()),
        ));
        let mut clicked_tile: Option<(usize, isize)> = None;
        let welcome = self.welcome_progress(now);
        for virtual_index in first_virtual..first_virtual.saturating_add(visible_slots) {
            let i = virtual_index.rem_euclid(entries.len() as isize) as usize;
            let item = &entries[i];
            let is_active = virtual_index == self.carousel_position;
            let size = if is_active { active_px } else { small };
            let x = ex
                + (virtual_index as f32 - offset) * step
                + if virtual_index > self.carousel_position {
                    small
                } else {
                    0.0
                };
            if x + size < ex - 4.0 || x > main_right + 4.0 {
                continue;
            }
            let y_bottom = tiles_bottom - if is_active { bob } else { 0.0 };
            let full_rect = Rect::from_min_size(egui::pos2(x, y_bottom - size), Vec2::splat(size));
            // Pendant la bienvenue, les tuiles éclosent en léger décalage depuis leur centre.
            let tile_scale = match welcome {
                Some(p) => {
                    let delay = 0.08 + (i as f32 * 0.05).min(0.24);
                    let local = ((p - delay) / 0.56).clamp(0.0, 1.0);
                    0.28 + 0.72 * ease_out_cubic(local)
                }
                None => 1.0,
            };
            let rect = if tile_scale < 1.0 {
                Rect::from_center_size(full_rect.center(), full_rect.size() * tile_scale)
            } else {
                full_rect
            };
            let icon = item.icon.and_then(|path| self.media.icon(ui.ctx(), path));
            if is_active {
                let accent = theme::color(item.art.accent);
                let pulse = if self.state.ambient {
                    (t * TAU / 3.2).sin() * 0.5 + 0.5
                } else {
                    0.5
                };
                // Halo coloré diffus (flou natif), puis ombre portée feutrée et ombre de contact.
                paint_soft_shadow(
                    &glow,
                    rect.expand(2.0),
                    CornerRadius::same(28),
                    rgba(
                        accent.r(),
                        accent.g(),
                        accent.b(),
                        (34.0 + 30.0 * pulse) as u8,
                    ),
                    30.0,
                );
                paint_soft_shadow(
                    &glow,
                    rect.translate(Vec2::new(0.0, 20.0)).shrink(10.0),
                    CornerRadius::same(26),
                    rgba(0, 0, 0, 170),
                    34.0,
                );
                paint_soft_shadow(
                    &glow,
                    rect.translate(Vec2::new(0.0, 4.0)),
                    CornerRadius::same(26),
                    rgba(0, 0, 0, 90),
                    10.0,
                );
                if let Some(icon) = &icon {
                    media::paint_icon_rounded(&vp, rect, 26.0, icon);
                } else if item.app {
                    paint_library_app_tile(&vp, rect, 26.0);
                } else {
                    art::paint_cover_rounded(
                        &vp,
                        rect,
                        item.art,
                        item.mono,
                        Some(item.tag),
                        26.0,
                        false,
                    );
                }
                vp.rect_stroke(
                    rect,
                    CornerRadius::same(26),
                    Stroke::new(2.0, theme::border_active()),
                    StrokeKind::Inside,
                );
                paint_rotating_ring(&vp, rect.shrink(3.0), 23.0, t);
                let sheen_phase = (t / 4.5).fract();
                if sheen_phase <= 0.55 {
                    let q = sheen_phase / 0.55;
                    let cx = rect.right() + rect.width() * 0.3 - q * (rect.width() * 1.6);
                    let half = rect.width() * 0.30;
                    let tilt = rect.height() * 0.35;
                    let band = vec![
                        egui::pos2(cx - half + tilt, rect.top()),
                        egui::pos2(cx + half + tilt, rect.top()),
                        egui::pos2(cx + half - tilt, rect.bottom()),
                        egui::pos2(cx - half - tilt, rect.bottom()),
                    ];
                    let clipped = vp.with_clip_rect(rect.shrink(2.0));
                    clipped.add(egui::Shape::convex_polygon(
                        band,
                        rgba(255, 255, 255, 40),
                        Stroke::NONE,
                    ));
                }
            } else {
                paint_soft_shadow(
                    &glow,
                    rect.translate(Vec2::new(0.0, 8.0)).shrink(6.0),
                    CornerRadius::same(18),
                    rgba(0, 0, 0, 90),
                    18.0,
                );
                if let Some(icon) = &icon {
                    media::paint_icon_rounded(&vp, rect, 18.0, icon);
                } else if item.app {
                    paint_library_app_tile(&vp, rect, 18.0);
                } else {
                    art::paint_cover_rounded(
                        &vp,
                        rect,
                        item.art,
                        item.mono,
                        Some(item.tag),
                        18.0,
                        false,
                    );
                }
                // Les tuiles en retrait s'assombrissent vers le bas : la tuile active reste la seule lumière.
                art::rounded_gradient(&vp, rect, 18.0, 8, |pos| {
                    let f = ((pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
                    rgba(4, 6, 11, (24.0 + 76.0 * f) as u8)
                });
                vp.rect_stroke(
                    rect,
                    CornerRadius::same(18),
                    Stroke::new(1.0, rgba(255, 255, 255, 46)),
                    StrokeKind::Inside,
                );
            }
            if let Some(installed) = item.installed {
                let center = egui::pos2(rect.max.x - 19.0, rect.max.y - 19.0);
                vp.circle_filled(center, 10.0, rgba(6, 10, 18, 209));
                vp.circle_stroke(center, 10.0, Stroke::new(1.0, rgba(255, 255, 255, 71)));
                let color = if installed {
                    theme::success()
                } else {
                    theme::ps_gold()
                };
                icons::paint_badge_glyph(&vp, center, installed, color);
            }
            let hit = rect.intersect(view);
            if hit.width() > 4.0 && hit.height() > 4.0 {
                let response = ui.interact(
                    hit,
                    ui.id().with(("zos-tile", games, virtual_index)),
                    Sense::click(),
                );
                if response.clicked() {
                    clicked_tile = Some((i, virtual_index));
                }
            }
        }

        // Masques de fondu gauche / droite du carrousel.
        let fade_left = (view.width() * 0.07).max(8.0);
        art::gradient_quad(
            painter,
            Rect::from_min_max(view.min, egui::pos2(view.left() + fade_left, view.bottom())),
            rgba(4, 6, 11, 140),
            rgba(4, 6, 11, 0),
            rgba(4, 6, 11, 140),
            rgba(4, 6, 11, 0),
        );
        let fade_right = (view.width() * 0.09).max(8.0);
        art::gradient_quad(
            painter,
            Rect::from_min_max(egui::pos2(view.right() - fade_right, view.top()), view.max),
            rgba(4, 6, 11, 0),
            rgba(4, 6, 11, 205),
            rgba(4, 6, 11, 0),
            rgba(4, 6, 11, 205),
        );

        // Repères en bas à droite du dock.
        let hints_cy = h - eb - 8.0 - chip * 0.5;
        draw_hints(painter, w - ex, hints_cy, hints, self.state.ambient, t);

        if clicked_primary {
            self.launch_current(now);
        }
        if clicked_details {
            self.open_drawer(now);
        }
        if let Some((target, virtual_target)) = clicked_tile {
            self.select_carousel(games, target, virtual_target, now);
        }
    }

    /// Application plein écran « Bibliothèque de jeux », façon PS5 : filtres, tri, grille à
    /// 5 colonnes et tuile sélectionnée agrandie (badge plateforme + titre).
    fn paint_library(
        &mut self,
        ui: &mut egui::Ui,
        painter: &Painter,
        full: Rect,
        now: Instant,
        t: f32,
    ) {
        let w = full.width();
        let h = full.height();
        let ex = edge_x(w);
        let header_y = 34.0;
        let title_font = theme::font_semibold(30.4);
        let title_h = text_size_font(painter, "Ag", title_font.clone()).y;
        painter.text(
            egui::pos2(ex, header_y),
            Align2::LEFT_TOP,
            "Bibliothèque de jeux",
            title_font,
            Color32::WHITE,
        );
        painter.text(
            egui::pos2(w - ex, header_y + title_h * 0.5),
            Align2::RIGHT_CENTER,
            &self.state.clock,
            theme::font_semibold(16.64),
            theme::text_primary(),
        );

        // Pastilles de filtre avec compteurs (la collection complète, puis les sous-ensembles).
        let pill_font = 13.12;
        let pill_h = 34.0;
        let pills_cy = header_y + title_h + 28.0;
        let mut clicked_filter: Option<LibraryFilter> = None;
        let mut x = ex;
        for filter in LibraryFilter::ALL {
            let count = GAMES
                .iter()
                .enumerate()
                .filter(|(index, game)| match filter {
                    LibraryFilter::All => true,
                    LibraryFilter::Installed => self.game_installed(*index),
                    LibraryFilter::Wine => !game.is_native(),
                    LibraryFilter::Native => game.is_native(),
                })
                .count();
            let label = format!("{} ({})", filter.label(), count);
            let sz = text_size_font(painter, &label, theme::font_semibold(pill_font));
            let rect = Rect::from_min_size(
                egui::pos2(x, pills_cy - pill_h * 0.5),
                Vec2::new(sz.x + 30.0, pill_h),
            );
            let active = filter == self.state.library_filter;
            let focused = active && self.state.library_filter_focus;
            let response = ui.interact(
                rect,
                ui.id().with(("zos-lib-filter", filter.label())),
                Sense::click(),
            );
            let radius = pill_radius(pill_h);
            if focused {
                // Anneau blanc net autour de la pastille active : le focus des filtres doit
                // rester lisible même quand la pastille est déjà blanche.
                paint_soft_shadow(
                    painter,
                    rect.expand(3.0),
                    radius,
                    rgba(255, 255, 255, 110),
                    18.0,
                );
                painter.rect_stroke(
                    rect.expand(3.0),
                    radius,
                    Stroke::new(2.0, rgba(255, 255, 255, 235)),
                    StrokeKind::Outside,
                );
            }
            if active {
                painter.rect_filled(rect, radius, rgba(246, 248, 252, 242));
                painter.rect_stroke(
                    rect,
                    radius,
                    Stroke::new(1.2, Color32::WHITE),
                    StrokeKind::Inside,
                );
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    &label,
                    theme::font_semibold(pill_font),
                    theme::dark_text(),
                );
            } else {
                painter.rect_filled(
                    rect,
                    radius,
                    if response.hovered() {
                        rgba(255, 255, 255, 36)
                    } else {
                        rgba(255, 255, 255, 19)
                    },
                );
                painter.rect_stroke(
                    rect,
                    radius,
                    Stroke::new(1.0, rgba(255, 255, 255, 50)),
                    StrokeKind::Inside,
                );
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    &label,
                    theme::font_semibold(pill_font),
                    theme::text_secondary(),
                );
            }
            if response.clicked() {
                clicked_filter = Some(filter);
            }
            x = rect.right() + 10.0;
        }

        // Tri : pilule cliquable à droite (ou touche T).
        let sort_label = format!("Trier par : {}", self.state.library_sort.label());
        let sort_font = theme::font_semibold(13.12);
        let sort_text_w = text_size_font(painter, &sort_label, sort_font.clone()).x;
        let sort_w = 14.0 + 18.0 + 8.0 + sort_text_w + 30.0;
        let sort_rect = Rect::from_min_size(
            egui::pos2(w - ex - sort_w, pills_cy - pill_h * 0.5),
            Vec2::new(sort_w, pill_h),
        );
        let sort_resp = ui.interact(sort_rect, ui.id().with("zos-lib-sort"), Sense::click());
        painter.rect_filled(
            sort_rect,
            pill_radius(pill_h),
            if sort_resp.hovered() {
                rgba(255, 255, 255, 42)
            } else {
                rgba(255, 255, 255, 18)
            },
        );
        painter.rect_stroke(
            sort_rect,
            pill_radius(pill_h),
            Stroke::new(1.0, rgba(255, 255, 255, 54)),
            StrokeKind::Inside,
        );
        icons::paint_option_icon(
            painter,
            egui::pos2(sort_rect.left() + 14.0 + 9.0, sort_rect.center().y),
            18.0,
            OptionGlyph::Sort,
            Color32::WHITE,
        );
        painter.text(
            egui::pos2(sort_rect.left() + 14.0 + 18.0 + 8.0, sort_rect.center().y),
            Align2::LEFT_CENTER,
            &sort_label,
            sort_font,
            theme::text_primary(),
        );
        let chev = egui::pos2(sort_rect.right() - 17.0, sort_rect.center().y);
        painter.add(egui::Shape::line(
            vec![
                chev + Vec2::new(-4.0, -2.0),
                chev + Vec2::new(0.0, 2.2),
                chev + Vec2::new(4.0, -2.0),
            ],
            Stroke::new(1.6, theme::text_secondary()),
        ));
        if sort_resp.clicked() {
            self.state.library_sort = self.state.library_sort.next();
            self.state.library_scroll = 0;
            self.clamp_library_selection();
            self.state.status = format!("Tri : {}", self.state.library_sort.label());
            self.audio.play(Sfx::SliderDown);
        }
        if let Some(filter) = clicked_filter {
            if self.state.library_filter != filter {
                self.state.library_filter = filter;
                self.state.library_scroll = 0;
                self.clamp_library_selection();
                self.state.status = format!("Filtre : {}", filter.label());
                self.audio.play(Sfx::SliderDown);
            }
            self.state.library_filter_focus = true;
        }

        // Grille 5 colonnes.
        let visible = self.library_items();
        let grid_top = pills_cy + pill_h * 0.5 + 24.0;
        let footer_h = 58.0;
        let grid_bottom = h - footer_h;
        let gap_x = 18.0;
        let avail = (w - 2.0 * ex).max(1.0);
        let card = ((avail - gap_x * (LIBRARY_COLS as f32 - 1.0)) / LIBRARY_COLS as f32)
            .clamp(60.0, 206.0);
        let grid_w = card * LIBRARY_COLS as f32 + gap_x * (LIBRARY_COLS as f32 - 1.0);
        let grid_left = ex + ((avail - grid_w) * 0.5).max(0.0);
        let row_gap = 36.0;
        let row_pitch = card + row_gap;
        let visible_rows = (((grid_bottom - grid_top) / row_pitch).floor() as usize).max(1);
        let total_rows = visible.len().div_ceil(LIBRARY_COLS);
        let selected_pos = visible
            .iter()
            .position(|index| *index == self.state.library_index)
            .unwrap_or(0);
        let selected_index = visible
            .get(selected_pos)
            .copied()
            .unwrap_or(self.state.library_index);
        let selected_row = selected_pos / LIBRARY_COLS;
        let max_scroll = total_rows.saturating_sub(visible_rows);
        if selected_row < self.state.library_scroll {
            self.state.library_scroll = selected_row;
        } else if selected_row >= self.state.library_scroll + visible_rows {
            self.state.library_scroll = selected_row + 1 - visible_rows;
        }
        self.state.library_scroll = self.state.library_scroll.min(max_scroll);
        let scroll = self.state.library_scroll;
        let options_open = self.options.is_some();

        let mut select_clicked: Option<usize> = None;
        let mut launch_clicked: Option<usize> = None;
        let mut deferred_selected: Option<(usize, Rect)> = None;

        for row in scroll..(scroll + visible_rows).min(total_rows) {
            for col in 0..LIBRARY_COLS {
                let pos = row * LIBRARY_COLS + col;
                let Some(&original) = visible.get(pos) else {
                    continue;
                };
                let cell = Rect::from_min_size(
                    egui::pos2(
                        grid_left + col as f32 * (card + gap_x),
                        grid_top + (row - scroll) as f32 * row_pitch,
                    ),
                    Vec2::splat(card),
                );
                if original == selected_index {
                    deferred_selected = Some((original, cell));
                    continue;
                }
                let response = if options_open {
                    None
                } else {
                    Some(ui.interact(
                        cell,
                        ui.id().with(("zos-lib-card", original)),
                        Sense::click(),
                    ))
                };
                let hovered = response.as_ref().is_some_and(|r| r.hovered());
                paint_soft_shadow(
                    painter,
                    cell.translate(Vec2::new(0.0, 7.0)).shrink(6.0),
                    CornerRadius::same(14),
                    rgba(0, 0, 0, if hovered { 140 } else { 90 }),
                    16.0,
                );
                let game = &GAMES[original];
                let icon = game
                    .media
                    .icon
                    .and_then(|path| self.media.icon(ui.ctx(), path));
                if let Some(icon) = &icon {
                    media::paint_icon_rounded(painter, cell, 14.0, icon);
                    media::paint_card_footer_shade(painter, cell, 14.0);
                } else {
                    art::paint_cover_rounded(
                        painter,
                        cell,
                        game.art,
                        game.mono,
                        Some(game.tag),
                        14.0,
                        false,
                    );
                    art::rounded_gradient(painter, cell, 14.0, 8, |pos| {
                        let f = ((pos.y - cell.top()) / cell.height().max(1.0)).clamp(0.0, 1.0);
                        rgba(4, 6, 11, (18.0 + 52.0 * f) as u8)
                    });
                }
                if self.state.running_game == Some(original) {
                    paint_game_state_badge(painter, cell, "En cours", theme::success());
                }
                painter.rect_stroke(
                    cell,
                    CornerRadius::same(14),
                    Stroke::new(
                        if hovered { 1.8 } else { 1.0 },
                        if hovered {
                            rgba(255, 255, 255, 170)
                        } else {
                            rgba(255, 255, 255, 34)
                        },
                    ),
                    StrokeKind::Inside,
                );
                if response.as_ref().is_some_and(|r| r.clicked()) {
                    select_clicked = Some(original);
                }
            }
        }

        // Tuile sélectionnée : agrandie, liseré blanc, badge plateforme et titre dessous.
        if let Some((original, cell)) = deferred_selected {
            let focus_grid = !self.state.library_filter_focus;
            let scale = if focus_grid { 1.10 } else { 1.05 };
            let rect = Rect::from_center_size(cell.center(), cell.size() * scale);
            let game = &GAMES[original];
            let accent = theme::color(game.art.accent);
            let pulse = if self.state.ambient && focus_grid {
                (t * TAU / 3.4).sin() * 0.5 + 0.5
            } else {
                0.0
            };
            paint_soft_shadow(
                painter,
                rect.expand(3.0),
                CornerRadius::same(20),
                rgba(
                    accent.r(),
                    accent.g(),
                    accent.b(),
                    (52.0 + 30.0 * pulse) as u8,
                ),
                28.0,
            );
            paint_soft_shadow(
                painter,
                rect.translate(Vec2::new(0.0, 12.0)),
                CornerRadius::same(18),
                rgba(0, 0, 0, 170),
                24.0,
            );
            let icon = game
                .media
                .icon
                .and_then(|path| self.media.icon(ui.ctx(), path));
            if let Some(icon) = &icon {
                media::paint_icon_rounded(painter, rect, 16.0, icon);
                media::paint_card_footer_shade(painter, rect, 16.0);
            } else {
                art::paint_cover_rounded(
                    painter,
                    rect,
                    game.art,
                    game.mono,
                    Some(game.tag),
                    16.0,
                    false,
                );
            }
            painter.rect_stroke(
                rect,
                CornerRadius::same(16),
                Stroke::new(
                    3.0,
                    if focus_grid {
                        Color32::WHITE
                    } else {
                        rgba(255, 255, 255, 185)
                    },
                ),
                StrokeKind::Inside,
            );
            // Cartouche plateforme, comme le badge PS4 de la bibliothèque PS5.
            let platform = if game.is_native() { "LINUX" } else { "PC" };
            paint_platform_badge(painter, rect, platform);
            if self.state.running_game == Some(original) {
                paint_game_state_badge(painter, rect, "En cours", theme::success());
            }
            // Titre sous la tuile agrandie.
            let name_font = theme::font_semibold(13.44);
            let name = truncate_to_width_font(painter, game.title, name_font.clone(), card + 28.0);
            let name_y = rect.bottom() + 6.0;
            for (dy, alpha) in [(2.0, 60u8), (1.0, 120)] {
                painter.text(
                    egui::pos2(rect.center().x, name_y + dy),
                    Align2::CENTER_TOP,
                    &name,
                    name_font.clone(),
                    rgba(0, 0, 0, alpha),
                );
            }
            painter.text(
                egui::pos2(rect.center().x, name_y),
                Align2::CENTER_TOP,
                &name,
                name_font,
                Color32::WHITE,
            );
            if !options_open && focus_grid {
                let response = ui.interact(rect, ui.id().with("zos-lib-selected"), Sense::click());
                if response.clicked() {
                    launch_clicked = Some(original);
                }
            }
        }

        if let Some(original) = select_clicked {
            self.select_library(original, now);
        } else if let Some(original) = launch_clicked {
            self.launch_library_game(original, now);
        }

        // Pied : état du jeu sélectionné à gauche, repères manette à droite.
        let footer_cy = h - 30.0;
        let selected_game = &GAMES[selected_index.min(GAMES.len() - 1)];
        let installed_label = if self.game_installed(selected_index) {
            "Installé"
        } else {
            "Non installé"
        };
        let meta = format!(
            "{} · {} · {} de jeu",
            installed_label, selected_game.runner, selected_game.hours
        );
        painter.text(
            egui::pos2(ex, footer_cy),
            Align2::LEFT_CENTER,
            meta,
            FontId::proportional(12.8),
            theme::text_secondary(),
        );
        let hints: &[(PsGlyph, &str)] = if options_open {
            &[(PsGlyph::Cross, "Valider"), (PsGlyph::Circle, "Fermer")]
        } else if self.state.library_filter_focus {
            &[(PsGlyph::Cross, "Grille"), (PsGlyph::Circle, "Retour")]
        } else {
            &[
                (PsGlyph::Cross, "Lancer"),
                (PsGlyph::Square, "Options"),
                (PsGlyph::Circle, "Retour"),
            ]
        };
        draw_hints(painter, w - ex, footer_cy, hints, self.state.ambient, t);

        // Menu d'options du jeu (pop-up PS5 translucide).
        if let Some(menu) = self.options {
            let game = menu.game.min(GAMES.len() - 1);
            let running = self.state.running_game == Some(game);
            let entries = game_option_entries(running);
            painter.rect_filled(full, CornerRadius::ZERO, rgba(2, 4, 9, 142));
            let row_h = 48.0;
            let row_gap = 2.0;
            let pad = 12.0;
            let panel_w = 448.0_f32.min(w - 32.0);
            let rows_h = entries.len() as f32 * (row_h + row_gap) - row_gap;
            let panel_rect =
                Rect::from_center_size(full.center(), Vec2::new(panel_w, pad * 2.0 + rows_h));
            paint_ps5_panel(painter, panel_rect, CornerRadius::same(20), 1.0);
            let mut clicked_option: Option<usize> = None;
            let mut hovered_option: Option<usize> = None;
            let pointer_moved = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
            for (index, (_, label, glyph)) in entries.iter().enumerate() {
                let rect = Rect::from_min_size(
                    egui::pos2(
                        panel_rect.left() + 8.0,
                        panel_rect.top() + pad + index as f32 * (row_h + row_gap),
                    ),
                    Vec2::new(panel_w - 16.0, row_h),
                );
                let response = ui.interact(
                    rect,
                    ui.id().with(("zos-lib-option", index)),
                    Sense::click(),
                );
                if pointer_moved && response.hovered() {
                    hovered_option = Some(index);
                }
                if response.clicked() {
                    clicked_option = Some(index);
                }
                paint_ps5_menu_row(
                    painter,
                    rect,
                    Some(*glyph),
                    label,
                    index == menu.focus,
                    false,
                    14.72,
                );
            }
            let clicked_outside = ui.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|pos| !panel_rect.contains(pos))
            });
            if let Some(index) = hovered_option {
                if let Some(open) = self.options.as_mut() {
                    if open.focus != index {
                        open.focus = index;
                        self.audio.play(Sfx::FocusMove);
                    }
                }
            }
            if let Some(index) = clicked_option {
                if let Some(open) = self.options.as_mut() {
                    open.focus = index;
                }
                let focus = self
                    .options
                    .map(|open| open.focus)
                    .unwrap_or(menu.focus)
                    .min(entries.len() - 1);
                let (option, _, _) = entries[focus];
                self.run_option_action(option, game, now);
            } else if clicked_outside {
                self.options = None;
                self.audio.play(Sfx::CloseOptionMenu);
            }
        }
    }

    /// Écran « Fermeture du jeu ou de l'application… » façon PS5 : fond assombri, vignette du
    /// jeu, titre, libellé et barre de progression.
    fn paint_closing(
        &mut self,
        ui: &mut egui::Ui,
        painter: &Painter,
        full: Rect,
        now: Instant,
        t: f32,
    ) {
        let w = full.width();
        let h = full.height();
        let style = self.current_art();
        let phase = if self.state.ambient {
            (t * 0.35).sin() * 1.4
        } else {
            0.0
        };
        self.paint_background(ui.ctx(), painter, full, now, style, phase, true);
        painter.rect_filled(full, CornerRadius::ZERO, rgba(2, 4, 8, 208));
        paint_vignette(painter, full);

        let index = self
            .closing_game
            .or(self.state.running_game)
            .unwrap_or(0)
            .min(GAMES.len() - 1);
        let game = &GAMES[index];
        let progress = self.closing_progress(now);

        let thumb = 104.0;
        let title_font = theme::font_semibold(21.6);
        let title_h = text_size_font(painter, "Ag", title_font.clone()).y;
        let sub_font = 14.08;
        let sub_h = text_size(painter, "Ag", sub_font).y;
        let bar_w = 300.0_f32.min(w - 120.0);
        let bar_h = 4.0;
        let total_h = thumb + 20.0 + title_h + 6.0 + sub_h + 26.0 + bar_h;
        let top = ((h - total_h) * 0.5).max(24.0);
        let cx = w * 0.5;

        // Vignette du jeu / de l'application.
        let thumb_rect =
            Rect::from_center_size(egui::pos2(cx, top + thumb * 0.5), Vec2::splat(thumb));
        let accent = theme::color(game.art.accent);
        let pulse = if self.state.ambient {
            (t * TAU / 3.6).sin() * 0.5 + 0.5
        } else {
            0.0
        };
        paint_soft_shadow(
            painter,
            thumb_rect.expand(3.0),
            CornerRadius::same(26),
            rgba(
                accent.r(),
                accent.g(),
                accent.b(),
                (44.0 + 24.0 * pulse) as u8,
            ),
            26.0,
        );
        paint_soft_shadow(
            painter,
            thumb_rect.translate(Vec2::new(0.0, 12.0)),
            CornerRadius::same(24),
            rgba(0, 0, 0, 170),
            24.0,
        );
        let icon = game
            .media
            .icon
            .and_then(|path| self.media.icon(ui.ctx(), path));
        if let Some(icon) = &icon {
            media::paint_icon_rounded(painter, thumb_rect, 22.0, icon);
        } else {
            art::paint_cover_rounded(
                painter,
                thumb_rect,
                game.art,
                game.mono,
                Some(game.tag),
                22.0,
                false,
            );
        }
        painter.rect_stroke(
            thumb_rect,
            CornerRadius::same(22),
            Stroke::new(1.5, rgba(255, 255, 255, 150)),
            StrokeKind::Inside,
        );

        let title_y = thumb_rect.bottom() + 20.0;
        painter.text(
            egui::pos2(cx, title_y),
            Align2::CENTER_TOP,
            game.title,
            title_font,
            Color32::WHITE,
        );
        let sub_y = title_y + title_h + 6.0;
        painter.text(
            egui::pos2(cx, sub_y),
            Align2::CENTER_TOP,
            "Fermeture du jeu ou de l'application…",
            FontId::proportional(sub_font),
            theme::text_secondary(),
        );
        let bar = Rect::from_min_size(
            egui::pos2(cx - bar_w * 0.5, sub_y + sub_h + 26.0),
            Vec2::new(bar_w, bar_h),
        );
        painter.rect_filled(bar, pill_radius(bar_h), rgba(255, 255, 255, 46));
        let fill_w = (bar.width() * progress).max(if progress > 0.0 { bar_h } else { 0.0 });
        if fill_w > 0.0 {
            let fill = Rect::from_min_size(bar.min, Vec2::new(fill_w, bar_h));
            painter.rect_filled(fill, pill_radius(bar_h), Color32::WHITE);
            paint_soft_shadow(
                painter,
                fill,
                pill_radius(bar_h),
                rgba(255, 255, 255, 70),
                8.0,
            );
        }
    }

    fn paint_settings(
        &mut self,
        ui: &mut egui::Ui,
        painter: &Painter,
        full: Rect,
        _now: Instant,
        t: f32,
    ) {
        let w = full.width();
        let h = full.height();
        let ex = edge_x(w);
        let wrap_top = 74.0 + 14.0;
        let wrap_w = (w - 2.0 * ex).clamp(1.0, 1040.0);
        let wrap_left = (w - wrap_w) * 0.5;
        let wrap_right = wrap_left + wrap_w;
        let heading_size = (w * 0.022).clamp(22.4, 30.4);
        let heading_h = text_size(painter, "Ag", heading_size).y;
        let open = self.state.settings_open;
        let pop_was_open = self.popover.is_some();
        // Le survol ne déplace le focus que si la souris bouge réellement : la manette ne doit
        // pas être ramenée en arrière par un curseur immobile resté au centre de l'écran.
        let pointer_moved = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
        let section_index = self.state.settings_index.min(SETTINGS_SECTIONS.len() - 1);
        let heading_font = theme::font_semibold(heading_size);
        let heading = if open {
            SETTINGS_SECTIONS[section_index].label
        } else {
            "Réglages"
        };
        painter.text(
            egui::pos2(wrap_left, wrap_top),
            Align2::LEFT_TOP,
            heading,
            heading_font.clone(),
            Color32::WHITE,
        );

        let mut header_h = heading_h;
        let mut back_clicked = false;
        if open {
            let label = "Retour aux réglages";
            let sz = ghost_glyph_pill_size(painter, label, 12.8);
            header_h = heading_h.max(sz.y);
            let rect = Rect::from_min_size(
                egui::pos2(wrap_right - sz.x, wrap_top + (heading_h - sz.y) * 0.5),
                sz,
            );
            let response = ui.interact(rect, ui.id().with("zos-settings-back"), Sense::click());
            paint_ghost_glyph_pill(
                painter,
                rect,
                PsGlyph::Circle,
                label,
                12.8,
                response.hovered(),
            );
            back_clicked = response.clicked() && !pop_was_open;
        }
        let content_top = wrap_top + header_h + 18.0;
        let hints_cy = h - 38.0;

        let mut clicked_root: Option<usize> = None;
        let mut clicked_group: Option<usize> = None;
        let mut clicked_entry: Option<usize> = None;

        if !open {
            // NIVEAU 1 : liste racine centrée, largeur 740 px, filet vertical à droite.
            let col_w = wrap_w.min(740.0);
            let col_left = (w - col_w) * 0.5;
            let visible_w = (col_w - 18.0).max(40.0);
            let row_font = 15.68;
            let row_h = text_size(painter, "Ag", row_font).y + 32.0;
            for (idx, section) in SETTINGS_SECTIONS.iter().enumerate() {
                let rect = Rect::from_min_size(
                    egui::pos2(col_left, content_top + idx as f32 * row_h),
                    Vec2::new(visible_w, row_h),
                );
                let focused = self.state.settings_index == idx;
                painter.rect_filled(
                    Rect::from_min_max(
                        egui::pos2(rect.left(), rect.bottom() - 1.0),
                        egui::pos2(rect.right(), rect.bottom()),
                    ),
                    CornerRadius::ZERO,
                    rgba(255, 255, 255, 31),
                );
                if focused {
                    paint_focus_row(painter, rect);
                    if self.state.ambient {
                        // Balayage lumineux sur la ligne active (zgRow).
                        let phase = (t / theme::ROW_SWEEP).fract();
                        let q = ease_out_cubic((phase / 0.6).min(1.0));
                        let cx = rect.left() + rect.width() * (-0.5 + 2.0 * q);
                        let half = rect.width() * 0.20;
                        let clip = painter.with_clip_rect(rect);
                        for (spread, alpha8) in [(1.0f32, 12u8), (0.62, 16u8), (0.3, 20u8)] {
                            let hw = half * spread;
                            let skew = 24.0;
                            let poly = vec![
                                egui::pos2(cx - hw + skew, rect.top()),
                                egui::pos2(cx + hw + skew, rect.top()),
                                egui::pos2(cx + hw - skew, rect.bottom()),
                                egui::pos2(cx - hw - skew, rect.bottom()),
                            ];
                            clip.add(egui::Shape::convex_polygon(
                                poly,
                                rgba(255, 255, 255, alpha8),
                                Stroke::NONE,
                            ));
                        }
                    }
                }
                let icon_center = egui::pos2(rect.left() + 18.0 + 11.0, rect.center().y);
                let icon_rect = Rect::from_center_size(icon_center, Vec2::splat(22.0));
                let icon_scale = if focused { 1.14 } else { 1.0 };
                let row_color = if focused {
                    theme::dark_text()
                } else {
                    Color32::WHITE
                };
                icons::paint_section_icon_colored(
                    painter,
                    Rect::from_center_size(icon_center, icon_rect.size() * icon_scale),
                    idx,
                    row_color,
                );
                painter.text(
                    egui::pos2(rect.left() + 18.0 + 22.0 + 16.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    section.label,
                    FontId::proportional(row_font),
                    row_color,
                );
                let response =
                    ui.interact(rect, ui.id().with(("zos-set-root", idx)), Sense::click());
                if !pop_was_open {
                    if pointer_moved && response.hovered() && self.state.settings_index != idx {
                        self.state.settings_index = idx;
                    }
                    if response.clicked() {
                        clicked_root = Some(idx);
                    }
                }
            }
            draw_hints(
                painter,
                wrap_right,
                hints_cy,
                &[(PsGlyph::Cross, "Ouvrir")],
                self.state.ambient,
                t,
            );
        } else {
            // NIVEAU 2 : deux colonnes (sous-rubriques 250 px + options).
            let section = &SETTINGS_SECTIONS[section_index];
            let groups = section.groups;
            let two_w = wrap_w.min(980.0);
            let two_left = (w - two_w) * 0.5;
            let left_w = 250.0;
            let col_gap = 44.0;
            let right_left = two_left + left_w + col_gap;
            let right_w = (two_w - left_w - col_gap).max(80.0);
            let row_font = 15.68;
            let sub_h = text_size(painter, "Ag", row_font).y + 26.0;

            if !groups.is_empty() {
                let active_group = self.state.settings_group_index.min(groups.len() - 1);
                for (gi, group) in groups.iter().enumerate() {
                    let rect = Rect::from_min_size(
                        egui::pos2(two_left, content_top + gi as f32 * (sub_h + 2.0)),
                        Vec2::new(left_w, sub_h),
                    );
                    let selected = gi == active_group;
                    let focused = !self.state.settings_focus_right && selected;
                    if focused {
                        paint_focus_row(painter, rect);
                    }
                    let color = if focused {
                        theme::dark_text()
                    } else if selected {
                        Color32::WHITE
                    } else {
                        theme::text_secondary()
                    };
                    painter.text(
                        egui::pos2(rect.left() + 16.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        group.label,
                        FontId::proportional(row_font),
                        color,
                    );
                    let response =
                        ui.interact(rect, ui.id().with(("zos-set-group", gi)), Sense::click());
                    if !pop_was_open {
                        if pointer_moved
                            && response.hovered()
                            && (self.state.settings_group_index != gi
                                || self.state.settings_focus_right)
                        {
                            self.state.settings_group_index = gi;
                            self.state.settings_focus_right = false;
                            self.state.settings_option_index = 0;
                        }
                        if response.clicked() {
                            clicked_group = Some(gi);
                        }
                    }
                }

                let group_index = self.state.settings_group_index.min(groups.len() - 1);
                let group = &groups[group_index];
                let title_font = theme::font_semibold(15.36);
                let title_h = text_size_font(painter, "Ag", title_font.clone()).y + 26.0;
                let title_rect = Rect::from_min_size(
                    egui::pos2(right_left, content_top),
                    Vec2::new(right_w, title_h),
                );
                painter.text(
                    egui::pos2(title_rect.left() + 16.0, title_rect.center().y),
                    Align2::LEFT_CENTER,
                    group.label,
                    title_font,
                    Color32::WHITE,
                );
                painter.rect_filled(
                    Rect::from_min_max(
                        egui::pos2(title_rect.left(), title_rect.bottom() - 1.0),
                        egui::pos2(title_rect.right(), title_rect.bottom()),
                    ),
                    CornerRadius::ZERO,
                    rgba(255, 255, 255, 31),
                );

                let entries = group.entries;
                if !entries.is_empty() {
                    let entry_h = text_size(painter, "Ag", row_font).y + 32.0;
                    let val_font = 14.72;
                    let active_entry = self.state.settings_option_index.min(entries.len() - 1);
                    let mut anchor: Option<Rect> = None;
                    for (ei, item) in entries.iter().enumerate() {
                        let rect = Rect::from_min_size(
                            egui::pos2(right_left, title_rect.bottom() + ei as f32 * entry_h),
                            Vec2::new(right_w, entry_h),
                        );
                        let focused = self.state.settings_focus_right && ei == active_entry;
                        painter.rect_filled(
                            Rect::from_min_max(
                                egui::pos2(rect.left(), rect.bottom() - 1.0),
                                egui::pos2(rect.right(), rect.bottom()),
                            ),
                            CornerRadius::ZERO,
                            rgba(255, 255, 255, 31),
                        );
                        if focused {
                            paint_focus_row(painter, rect);
                            anchor = Some(rect);
                        }
                        painter.text(
                            egui::pos2(rect.left() + 18.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            item.label,
                            FontId::proportional(row_font),
                            if focused {
                                theme::dark_text()
                            } else {
                                Color32::WHITE
                            },
                        );
                        let value = self.entry_value(section_index, group_index, ei);
                        let val_color = if focused {
                            rgba(10, 12, 16, 190)
                        } else {
                            theme::text_secondary()
                        };
                        painter.text(
                            egui::pos2(rect.right() - 18.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            value,
                            FontId::proportional(val_font),
                            val_color,
                        );
                        let response =
                            ui.interact(rect, ui.id().with(("zos-set-entry", ei)), Sense::click());
                        if !pop_was_open {
                            if pointer_moved
                                && response.hovered()
                                && (!self.state.settings_focus_right
                                    || self.state.settings_option_index != ei)
                            {
                                self.state.settings_focus_right = true;
                                self.state.settings_option_index = ei;
                            }
                            if response.clicked() {
                                self.state.settings_focus_right = true;
                                self.state.settings_option_index = ei;
                                clicked_entry = Some(ei);
                            }
                        }
                    }
                    if let Some(rect) = anchor {
                        self.popover_anchor = Some(rect);
                    }
                }
            }
            draw_hints(
                painter,
                wrap_right,
                hints_cy,
                &[
                    (PsGlyph::Cross, "Sélectionner"),
                    (PsGlyph::Circle, "Retour"),
                ],
                self.state.ambient,
                t,
            );
        }

        // Popover contextuel PS5 ancré à droite de la ligne focus : carte de verre sombre
        // arrondie, rangées à coche à droite et pastille blanche sur l'option survolée.
        if let Some(pop) = self.popover {
            let count = pop.options.len().max(1);
            let opt_font = 15.04;
            let opt_h = text_size(painter, "Ag", opt_font).y + 24.0;
            let pad = 8.0;
            let mut max_text = 0.0f32;
            for option in pop.options {
                max_text = max_text.max(text_size(painter, option, opt_font).x);
            }
            let pop_w = (18.0 + max_text + 24.0 + 34.0).max(240.0);
            let pop_h = pop.options.len() as f32 * opt_h + pad * 2.0;
            let anchor = self.popover_anchor.unwrap_or_else(|| {
                Rect::from_min_size(
                    egui::pos2(wrap_right - 340.0, content_top + 80.0),
                    Vec2::new(340.0, opt_h),
                )
            });
            let pop_top = anchor
                .top()
                .min(h - pop_h - 16.0)
                .max(82.0)
                .min((h - pop_h - 16.0).max(16.0));
            let pop_left = (anchor.right() - 234.0)
                .max(16.0)
                .min((w - pop_w - 16.0).max(16.0));
            let pop_rect =
                Rect::from_min_size(egui::pos2(pop_left, pop_top), Vec2::new(pop_w, pop_h));
            paint_ps5_panel(painter, pop_rect, CornerRadius::same(20), 1.0);

            let mut hovered_opt: Option<usize> = None;
            let mut clicked_opt: Option<usize> = None;
            for idx in 0..count {
                let rect = Rect::from_min_size(
                    egui::pos2(
                        pop_rect.left() + 6.0,
                        pop_rect.top() + pad + idx as f32 * opt_h,
                    ),
                    Vec2::new(pop_w - 12.0, opt_h),
                );
                let response =
                    ui.interact(rect, ui.id().with(("zos-pop-opt", idx)), Sense::click());
                if pointer_moved && response.hovered() {
                    hovered_opt = Some(idx);
                }
                if response.clicked() {
                    clicked_opt = Some(idx);
                }
            }
            let focus_now = hovered_opt.unwrap_or(pop.focus.min(count - 1));
            let current = self
                .state
                .settings_choice
                .get(pop.flat)
                .copied()
                .unwrap_or(0);
            for (idx, option) in pop.options.iter().enumerate() {
                let rect = Rect::from_min_size(
                    egui::pos2(
                        pop_rect.left() + 6.0,
                        pop_rect.top() + pad + idx as f32 * opt_h,
                    ),
                    Vec2::new(pop_w - 12.0, (opt_h - 2.0).max(1.0)),
                );
                paint_ps5_menu_row(
                    painter,
                    rect,
                    None,
                    option,
                    idx == focus_now,
                    idx == current,
                    opt_font,
                );
            }
            if let Some(clicked) = clicked_opt {
                self.apply_choice(pop.section, pop.group, pop.entry, pop.flat, clicked);
            } else {
                if let Some(hovered) = hovered_opt {
                    if let Some(state_pop) = self.popover.as_mut() {
                        state_pop.focus = hovered;
                    }
                }
                let any_click = ui.input(|i| i.pointer.any_click());
                if any_click {
                    let inside = ui.input(|i| {
                        i.pointer
                            .interact_pos()
                            .map(|p| pop_rect.contains(p))
                            .unwrap_or(false)
                    });
                    if !inside {
                        self.popover = None;
                        self.audio.play(Sfx::CloseOptionMenu);
                    }
                }
            }
            return;
        }

        if back_clicked {
            self.handle_settings_back();
            return;
        }
        if let Some(idx) = clicked_root {
            self.open_settings_section(idx);
        }
        if let Some(gi) = clicked_group {
            let groups_len = SETTINGS_SECTIONS[section_index].groups.len();
            if groups_len > 0 {
                self.state.settings_group_index = gi.min(groups_len - 1);
                self.state.settings_option_index = 0;
                self.state.settings_focus_right = true;
                self.audio.play(Sfx::Confirm);
            }
        }
        if let Some(ei) = clicked_entry {
            let groups = SETTINGS_SECTIONS[section_index].groups;
            let gi = self
                .state
                .settings_group_index
                .min(groups.len().saturating_sub(1));
            let entries_len = groups.get(gi).map(|g| g.entries.len()).unwrap_or(0);
            self.state.settings_option_index = ei.min(entries_len.saturating_sub(1));
            self.state.settings_focus_right = true;
            self.handle_settings_confirm();
        }
    }

    fn paint_drawer(
        &mut self,
        ui: &mut egui::Ui,
        painter: &Painter,
        full: Rect,
        now: Instant,
        t: f32,
    ) {
        let w = full.width();
        let h = full.height();
        let dw = (w * 0.92).min(452.0);
        let anim = self
            .drawer_started
            .map(|started| {
                (now.saturating_duration_since(started).as_secs_f32() / 0.4).clamp(0.0, 1.0)
            })
            .unwrap_or(1.0);
        let slide = ease_out_cubic(anim);
        let margin = 22.0;
        let panel_h = (h - margin * 2.0).max(200.0);
        let left = (w - dw - margin) + (1.0 - slide) * (dw + margin + 28.0);
        let panel = Rect::from_min_size(egui::pos2(left, margin), Vec2::new(dw, panel_h));
        // Voile discret : la coque en retrait s'efface derrière la carte PS5.
        painter.rect_filled(full, CornerRadius::ZERO, rgba(2, 4, 9, (96.0 * anim) as u8));
        paint_ps5_panel(painter, panel, CornerRadius::same(24), 1.0);

        let pad_x = 24.0;
        let pad_y = 24.0;
        let cx = left + pad_x;
        let cw = (dw - pad_x * 2.0).max(60.0);
        let right = cx + cw;
        let index = self.state.game_index.min(GAMES.len() - 1);
        let game = GAMES[index];
        let installed = self.game_installed(index);

        // En-tête : label, titre du jeu, pastille « Échap ».
        let small_font = 11.52;
        let small_h = text_size(painter, "AG", small_font).y;
        painter.text(
            egui::pos2(cx, pad_y),
            Align2::LEFT_TOP,
            "LUTRIS 0.5.23 • MICRO-PONT",
            FontId::proportional(small_font),
            theme::text_secondary(),
        );
        let title_size = 17.92;
        let title_font = theme::font_semibold(title_size);
        let title_h = text_size_font(painter, "Ag", title_font.clone()).y;
        let title_top = pad_y + small_h + 2.0;
        let close_sz = ghost_pill_size(painter, "Échap", 12.8);
        let close_rect = Rect::from_min_size(
            egui::pos2(
                right - close_sz.x,
                pad_y + (small_h + 2.0 + title_h - close_sz.y) * 0.5,
            ),
            close_sz,
        );
        let close_resp = ui.interact(close_rect, ui.id().with("zos-drawer-close"), Sense::click());
        paint_ghost_pill(painter, close_rect, "Échap", 12.8, close_resp.hovered());
        let title_max = (cw - close_sz.x - 12.0).max(40.0);
        let title = truncate_to_width_font(painter, game.title, title_font.clone(), title_max);
        painter.text(
            egui::pos2(cx, title_top),
            Align2::LEFT_TOP,
            title,
            title_font,
            Color32::WHITE,
        );
        let border_y = title_top + title_h + 14.0;
        painter.rect_filled(
            Rect::from_min_max(egui::pos2(cx, border_y), egui::pos2(right, border_y + 1.0)),
            CornerRadius::ZERO,
            theme::border_subtle(),
        );

        // Liste : runner + interrupteurs + boîte d'opération.
        let mut y = border_y + 1.0 + 16.0;
        let label_font = 12.8;
        let label_h = text_size(painter, "Ag", label_font).y;
        painter.text(
            egui::pos2(cx, y),
            Align2::LEFT_TOP,
            "Runner actif",
            FontId::proportional(label_font),
            theme::text_secondary(),
        );
        let sel_font = 14.08;
        let sel_h = text_size(painter, "Ag", sel_font).y + 22.0;
        let sel_rect = Rect::from_min_size(egui::pos2(cx, y + label_h + 6.0), Vec2::new(cw, sel_h));
        let runner_index = self.state.drawer.runner_index.min(RUNNERS.len() - 1);
        let focus_runner = self.state.drawer.focus == 0;
        if focus_runner {
            paint_focus_pill(painter, sel_rect);
        } else {
            painter.rect_filled(sel_rect, CornerRadius::same(12), rgba(255, 255, 255, 16));
            painter.rect_stroke(
                sel_rect,
                CornerRadius::same(12),
                Stroke::new(1.0, rgba(255, 255, 255, 34)),
                StrokeKind::Inside,
            );
        }
        let runner_text = match runner_index {
            0 => "wine-ge-8-26 (Recommandé)",
            1 => "proton-experimental",
            _ => "linux-native",
        };
        let runner_text = truncate_to_width(painter, runner_text, sel_font, cw - 48.0);
        let runner_color = if focus_runner {
            theme::dark_text()
        } else {
            Color32::WHITE
        };
        icons::paint_option_icon(
            painter,
            egui::pos2(sel_rect.left() + 20.0, sel_rect.center().y),
            18.0,
            OptionGlyph::Content,
            runner_color,
        );
        painter.text(
            egui::pos2(sel_rect.left() + 38.0, sel_rect.center().y),
            Align2::LEFT_CENTER,
            runner_text,
            FontId::proportional(sel_font),
            runner_color,
        );
        let chev = egui::pos2(sel_rect.right() - 18.0, sel_rect.center().y);
        painter.add(egui::Shape::line(
            vec![
                chev + Vec2::new(-4.5, -2.2),
                chev + Vec2::new(0.0, 2.4),
                chev + Vec2::new(4.5, -2.2),
            ],
            Stroke::new(
                1.6,
                if focus_runner {
                    theme::dark_text()
                } else {
                    theme::text_secondary()
                },
            ),
        ));
        let sel_resp = ui.interact(sel_rect, ui.id().with("zos-drawer-runner"), Sense::click());
        let new_runner = if sel_resp.clicked() {
            Some((runner_index + 1) % RUNNERS.len())
        } else {
            None
        };
        y = sel_rect.bottom() + 12.0;

        let toggle_font = 13.76;
        let toggle_h = text_size(painter, "Ag", toggle_font).y + 20.0;
        let toggles: [(&str, Option<&str>); 3] = [
            ("DXVK (DirectX 9/10/11", Some("Vulkan)")),
            ("VKD3D-Proton (DirectX 12", Some("Vulkan)")),
            ("Feral GameMode + Esync/Fsync", None),
        ];
        let mut toggle_clicked: Option<usize> = None;
        for (ti, (before, after)) in toggles.iter().enumerate() {
            let rect = Rect::from_min_size(egui::pos2(cx, y), Vec2::new(cw, toggle_h));
            let focused = self.state.drawer.focus == ti + 1;
            let on = match ti {
                0 => self.state.drawer.dxvk,
                1 => self.state.drawer.vkd3d,
                _ => self.state.drawer.gamemode,
            };
            let row_color = if focused {
                theme::dark_text()
            } else {
                Color32::WHITE
            };
            if focused {
                paint_focus_pill(painter, rect);
            } else {
                painter.rect_filled(rect, CornerRadius::same(12), rgba(255, 255, 255, 14));
            }
            icons::paint_option_icon(
                painter,
                egui::pos2(rect.left() + 20.0, rect.center().y),
                18.0,
                OptionGlyph::Updates,
                row_color,
            );
            if let Some(after) = after {
                paint_label_with_arrow_colored(
                    painter,
                    rect.left() + 38.0,
                    rect.center().y,
                    toggle_font,
                    before,
                    after,
                    row_color,
                );
            } else {
                let text =
                    truncate_to_width(painter, before, toggle_font, cw - 38.0 - 24.0 - 44.0 - 10.0);
                painter.text(
                    egui::pos2(rect.left() + 38.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(toggle_font),
                    row_color,
                );
            }
            let sw = Rect::from_min_size(
                egui::pos2(rect.right() - 12.0 - 44.0, rect.center().y - 12.0),
                Vec2::new(44.0, 24.0),
            );
            if on {
                painter.rect_stroke(
                    sw.expand(2.5),
                    pill_radius(29.0),
                    Stroke::new(4.0, rgba(56, 189, 248, 50)),
                    StrokeKind::Middle,
                );
                painter.rect_filled(sw, pill_radius(24.0), theme::ps_cyan());
            } else {
                painter.rect_filled(sw, pill_radius(24.0), rgba(255, 255, 255, 41));
            }
            let knob_x = sw.left() + 12.0 + if on { 20.0 } else { 0.0 };
            painter.circle_filled(egui::pos2(knob_x, sw.center().y), 9.0, Color32::WHITE);
            let resp = ui.interact(
                rect,
                ui.id().with(("zos-drawer-toggle", ti)),
                Sense::click(),
            );
            if resp.clicked() {
                toggle_clicked = Some(ti);
                self.state.drawer.focus = ti + 1;
            }
            y = rect.bottom() + 12.0;
        }

        if self.state.drawer.running {
            let progress = self.state.drawer.progress.clamp(0.0, 1.0);
            let step_font = 12.48;
            let step_h = text_size(painter, "Ag", step_font).y;
            let box_h = 12.0 + step_h + 8.0 + 6.0 + 12.0;
            let rect = Rect::from_min_size(egui::pos2(cx, y), Vec2::new(cw, box_h));
            painter.rect_filled(rect, CornerRadius::same(12), rgba(0, 0, 0, 97));
            painter.rect_stroke(
                rect,
                CornerRadius::same(12),
                Stroke::new(1.0, theme::border_subtle()),
                StrokeKind::Inside,
            );
            const STEPS: [&str; 5] = [
                "Vérification runners_installed...",
                "Téléchargement de l'installeur...",
                "Extraction des archives...",
                "Écriture configuration YAML...",
                "Mise à jour SQLite pga.db...",
            ];
            let step_index = ((progress * 5.0).floor() as usize).min(STEPS.len() - 1);
            let row_cy = rect.top() + 12.0 + step_h * 0.5;
            painter.text(
                egui::pos2(rect.left() + 12.0, row_cy),
                Align2::LEFT_CENTER,
                STEPS[step_index],
                FontId::proportional(step_font),
                Color32::WHITE,
            );
            let pct = format!("{}%", (progress * 100.0).round() as u32);
            painter.text(
                egui::pos2(rect.right() - 12.0, row_cy),
                Align2::RIGHT_CENTER,
                pct,
                FontId::proportional(step_font),
                Color32::WHITE,
            );
            let bar = Rect::from_min_size(
                egui::pos2(rect.left() + 12.0, rect.top() + 12.0 + step_h + 8.0),
                Vec2::new(rect.width() - 24.0, 6.0),
            );
            painter.rect_filled(bar, CornerRadius::same(3), rgba(255, 255, 255, 36));
            if progress > 0.0 {
                let fill = Rect::from_min_size(
                    bar.min,
                    Vec2::new(
                        (bar.width() * progress).max(6.0).min(bar.width()),
                        bar.height(),
                    ),
                );
                art::gradient_quad(
                    painter,
                    fill,
                    theme::ps_blue(),
                    theme::ps_cyan(),
                    theme::ps_blue(),
                    theme::ps_cyan(),
                );
                if self.state.ambient {
                    let clip = painter.with_clip_rect(fill);
                    let phase = (t / 1.1).fract();
                    let sx = fill.left() - 26.0 + (fill.width() + 52.0) * phase;
                    let left_start = (sx - 26.0).max(fill.left());
                    let left_end = sx.min(fill.right());
                    if left_end > left_start + 0.5 {
                        art::gradient_quad(
                            &clip,
                            Rect::from_min_max(
                                egui::pos2(left_start, fill.top()),
                                egui::pos2(left_end, fill.bottom()),
                            ),
                            rgba(255, 255, 255, 0),
                            rgba(255, 255, 255, 130),
                            rgba(255, 255, 255, 0),
                            rgba(255, 255, 255, 130),
                        );
                    }
                    let right_start = sx.max(fill.left());
                    let right_end = (sx + 26.0).min(fill.right());
                    if right_end > right_start + 0.5 {
                        art::gradient_quad(
                            &clip,
                            Rect::from_min_max(
                                egui::pos2(right_start, fill.top()),
                                egui::pos2(right_end, fill.bottom()),
                            ),
                            rgba(255, 255, 255, 130),
                            rgba(255, 255, 255, 0),
                            rgba(255, 255, 255, 130),
                            rgba(255, 255, 255, 0),
                        );
                    }
                }
            }
        }

        // Pied : action principale blanche ou bouton danger-soft pendant l'installation.
        let btn_font = 14.08;
        let btn_h = text_size(painter, "Ag", btn_font).y + 22.0 + 2.0;
        let btn_bottom = panel.bottom() - pad_y;
        let btn_top = btn_bottom - btn_h;
        let footer_border_y = btn_top - 14.0;
        painter.rect_filled(
            Rect::from_min_max(
                egui::pos2(cx, footer_border_y),
                egui::pos2(right, footer_border_y + 1.0),
            ),
            CornerRadius::ZERO,
            theme::border_subtle(),
        );
        let focus_action = self.state.drawer.focus == 4;
        let action_clicked = if self.state.drawer.running {
            let label = "Annuler";
            let danger_font = 13.44;
            let danger_w = text_size(painter, label, danger_font).x + 28.0;
            let danger_h = text_size(painter, "Ag", danger_font).y + 22.0 + 2.0;
            let rect = Rect::from_min_size(
                egui::pos2(cx, btn_bottom - danger_h),
                Vec2::new(danger_w, danger_h),
            );
            painter.rect_filled(rect, CornerRadius::same(12), rgba(239, 68, 68, 46));
            painter.rect_stroke(
                rect,
                CornerRadius::same(12),
                Stroke::new(
                    1.0,
                    if focus_action {
                        rgba(255, 255, 255, 184)
                    } else {
                        rgba(239, 68, 68, 107)
                    },
                ),
                StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(danger_font),
                Color32::from_rgb(252, 165, 165),
            );
            ui.interact(rect, ui.id().with("zos-drawer-action"), Sense::click())
                .clicked()
        } else {
            let label = if installed {
                "Appliquer & Jouer"
            } else {
                "Installer via Bridge"
            };
            let rect = Rect::from_min_size(egui::pos2(cx, btn_top), Vec2::new(cw, btn_h));
            painter.rect_filled(rect, CornerRadius::same(12), Color32::WHITE);
            if focus_action {
                painter.rect_stroke(
                    rect.expand(2.0),
                    CornerRadius::same(14),
                    Stroke::new(2.0, rgba(255, 255, 255, 120)),
                    StrokeKind::Middle,
                );
            }
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(btn_font),
                theme::dark_text(),
            );
            ui.interact(rect, ui.id().with("zos-drawer-action"), Sense::click())
                .clicked()
        };

        if close_resp.clicked() {
            self.state.layer = Layer::Home;
            self.op_started = None;
            self.audio.play(Sfx::CloseOptionMenu);
            return;
        }
        if let Some(r) = new_runner {
            self.state.drawer.runner_index = r;
            self.state.drawer.focus = 0;
            self.audio.play(Sfx::FocusMove);
        }
        if let Some(ti) = toggle_clicked {
            match ti {
                0 => {
                    self.state.drawer.dxvk = !self.state.drawer.dxvk;
                    self.play_toggle_sound(self.state.drawer.dxvk);
                }
                1 => {
                    self.state.drawer.vkd3d = !self.state.drawer.vkd3d;
                    self.play_toggle_sound(self.state.drawer.vkd3d);
                }
                _ => {
                    self.state.drawer.gamemode = !self.state.drawer.gamemode;
                    self.play_toggle_sound(self.state.drawer.gamemode);
                }
            }
        }
        if action_clicked {
            self.state.drawer.focus = 4;
            self.drawer_activate(now);
        }
    }

    /// Centre de contrôle minimaliste : barre d'icônes en bas, panneau contextuel au-dessus
    /// de l'icône active (téléchargements, compte, alimentation), comme sur PS5.
    fn paint_control(
        &mut self,
        ui: &mut egui::Ui,
        painter: &Painter,
        full: Rect,
        now: Instant,
        t: f32,
    ) {
        let w = full.width();
        let h = full.height();
        let anim = self
            .control_started
            .map(|started| {
                (now.saturating_duration_since(started).as_secs_f32() / CC_DURATION_SECS)
                    .clamp(0.0, 1.0)
            })
            .unwrap_or(1.0);
        let slide = ease_out_cubic(anim);
        let a = anim.clamp(0.0, 1.0);
        let _ = t;

        // Voile sombre + ombre basse pour détacher la barre du héros.
        painter.rect_filled(full, CornerRadius::ZERO, rgba(3, 5, 9, (108.0 * a) as u8));
        painter.add(egui::Shape::Rect(
            egui::epaint::RectShape::filled(
                Rect::from_min_max(egui::pos2(0.0, h - 170.0), egui::pos2(w, h)),
                CornerRadius::ZERO,
                rgba(0, 0, 0, (96.0 * a) as u8),
            )
            .with_blur_width(70.0),
        ));

        let n = CONTROL_ITEMS.len();
        let spacing = 58.0;
        let bar_cy = h - 66.0 + (1.0 - slide) * 18.0;
        let cx = w * 0.5;
        let centers: Vec<Pos2> = (0..n)
            .map(|i| egui::pos2(cx + (i as f32 - (n - 1) as f32 * 0.5) * spacing, bar_cy))
            .collect();

        // Zones cliquables des icônes (même taille que le cercle sélectionné, avec marge).
        let hit = 46.0;
        let responses: Vec<_> = (0..n)
            .map(|i| {
                ui.interact(
                    Rect::from_center_size(centers[i], Vec2::splat(hit)),
                    ui.id().with(("zos-cc-icon", i)),
                    Sense::click(),
                )
            })
            .collect();
        let hovered_icon = responses.iter().position(|r| r.hovered() || r.clicked());
        let clicked_icon = responses.iter().position(|r| r.clicked());
        if let Some(i) = hovered_icon {
            if self.control_focus != i {
                self.control_focus = i;
                if i == CC_POWER {
                    self.control_power_focus = 0;
                }
                self.audio.play(Sfx::FocusMove);
            }
        }
        let focus = self.control_focus.min(n - 1);
        let fade = |c: Color32| theme::with_opacity(c, a);

        // --- Panneau contextuel ancré au-dessus de l'icône active ---
        let label_cy = bar_cy - 34.0;
        let panel_bottom = bar_cy - 60.0;
        let pad = 16.0;
        let title_size = 14.4;
        let title_font = theme::font_semibold(title_size);
        let mut action_switch_account = false;
        let mut action_power: Option<usize> = None;

        match focus {
            CC_DOWNLOADS => {
                let title = CONTROL_ITEMS[CC_DOWNLOADS];
                let title_h = text_size_font(painter, title, title_font.clone()).y;
                let primary = "Aucun téléchargement en cours";
                let primary_size = 15.36;
                let primary_font = theme::font_semibold(primary_size);
                let primary_h = text_size_font(painter, primary, primary_font.clone()).y;
                let sub_size = 12.16;
                let installed = self.installed.iter().filter(|done| **done).count();
                let total = GAMES.len();
                let pending = total.saturating_sub(installed);
                let sub = if pending == 0 {
                    format!("{total} jeux installés · Tout est à jour")
                } else {
                    format!("{installed} jeux installés · {pending} à installer")
                };
                let sub_h = text_size(painter, &sub, sub_size).y;
                let body_h = primary_h + 5.0 + sub_h;
                let panel_w = 348.0;
                let panel_h = pad + title_h + 14.0 + body_h + pad;
                let px = clamp_panel_x(centers[focus].x - panel_w * 0.5, panel_w, full);
                let panel = Rect::from_min_size(
                    egui::pos2(px, panel_bottom - panel_h),
                    Vec2::new(panel_w, panel_h),
                );
                paint_cc_panel(painter, panel, a);

                painter.text(
                    egui::pos2(panel.left() + pad, panel.top() + pad + title_h * 0.5),
                    Align2::LEFT_CENTER,
                    title,
                    title_font.clone(),
                    fade(theme::text_primary()),
                );
                let body_top = panel.top() + pad + title_h + 14.0;
                let icon_center = egui::pos2(panel.left() + pad + 18.0, body_top + body_h * 0.5);
                painter.circle_filled(icon_center, 18.0, rgba(255, 255, 255, (20.0 * a) as u8));
                icons::paint_control_icon(
                    painter,
                    icon_center,
                    20.0,
                    ControlGlyph::Downloads,
                    fade(theme::text_primary()),
                );
                let text_x = panel.left() + pad + 48.0;
                painter.text(
                    egui::pos2(text_x, body_top + primary_h * 0.5),
                    Align2::LEFT_CENTER,
                    primary,
                    primary_font,
                    fade(theme::text_primary()),
                );
                painter.text(
                    egui::pos2(text_x, body_top + primary_h + 5.0 + sub_h * 0.5),
                    Align2::LEFT_CENTER,
                    sub,
                    FontId::proportional(sub_size),
                    fade(theme::text_secondary()),
                );
            }
            CC_ACCOUNT => {
                let title = CONTROL_ITEMS[CC_ACCOUNT];
                let title_h = text_size_font(painter, title, title_font.clone()).y;
                let account = self.account_value();
                let row_h = 46.0;
                let gap = 6.0;
                let panel_w = 326.0;
                let panel_h = pad + title_h + 12.0 + row_h + gap + row_h + pad;
                let px = clamp_panel_x(centers[focus].x - panel_w * 0.5, panel_w, full);
                let panel = Rect::from_min_size(
                    egui::pos2(px, panel_bottom - panel_h),
                    Vec2::new(panel_w, panel_h),
                );
                paint_cc_panel(painter, panel, a);

                painter.text(
                    egui::pos2(panel.left() + pad, panel.top() + pad + title_h * 0.5),
                    Align2::LEFT_CENTER,
                    title,
                    title_font.clone(),
                    fade(theme::text_primary()),
                );
                let info_rect = Rect::from_min_size(
                    egui::pos2(panel.left() + 10.0, panel.top() + pad + title_h + 12.0),
                    Vec2::new(panel_w - 20.0, row_h),
                );
                // Ligne compte courant : avatar + nom + rôle.
                let avatar = egui::pos2(info_rect.left() + 24.0, info_rect.center().y);
                painter.circle_filled(avatar, 17.0, rgba(255, 255, 255, (26.0 * a) as u8));
                painter.circle_stroke(
                    avatar,
                    16.5,
                    Stroke::new(1.0, rgba(255, 255, 255, (70.0 * a) as u8)),
                );
                let initial = account
                    .chars()
                    .next()
                    .unwrap_or('Z')
                    .to_uppercase()
                    .to_string();
                painter.text(
                    avatar,
                    Align2::CENTER_CENTER,
                    initial,
                    FontId::proportional(14.72),
                    fade(theme::text_primary()),
                );
                painter.text(
                    egui::pos2(info_rect.left() + 50.0, info_rect.center().y - 8.0),
                    Align2::LEFT_CENTER,
                    &account,
                    FontId::proportional(14.4),
                    fade(theme::text_primary()),
                );
                painter.text(
                    egui::pos2(info_rect.left() + 50.0, info_rect.center().y + 9.0),
                    Align2::LEFT_CENTER,
                    "Utilisateur actif",
                    FontId::proportional(11.52),
                    fade(theme::text_muted()),
                );

                // Action unique : changer de compte (mise en avant, comme PS5).
                let action_rect = Rect::from_min_size(
                    egui::pos2(panel.left() + 10.0, info_rect.bottom() + gap),
                    Vec2::new(panel_w - 20.0, row_h),
                );
                let resp = ui.interact(
                    action_rect,
                    ui.id().with("zos-cc-switch-account"),
                    Sense::click(),
                );
                paint_cc_row_bg(painter, action_rect, true, a);
                let focused_ink = theme::with_opacity(theme::dark_text(), a);
                icons::paint_control_icon(
                    painter,
                    egui::pos2(action_rect.left() + 28.0, action_rect.center().y),
                    22.0,
                    ControlGlyph::SwitchUser,
                    focused_ink,
                );
                painter.text(
                    egui::pos2(action_rect.left() + 54.0, action_rect.center().y),
                    Align2::LEFT_CENTER,
                    "Changer de compte",
                    FontId::proportional(14.08),
                    focused_ink,
                );
                painter.text(
                    egui::pos2(action_rect.right() - 14.0, action_rect.center().y),
                    Align2::RIGHT_CENTER,
                    "Entrée",
                    FontId::proportional(11.2),
                    theme::with_opacity(theme::dark_text(), a * 0.62),
                );
                if resp.clicked() {
                    action_switch_account = true;
                }
            }
            CC_POWER => {
                let title = CONTROL_ITEMS[CC_POWER];
                let title_h = text_size_font(painter, title, title_font.clone()).y;
                let options: [(&str, &str, ControlGlyph); 2] = [
                    (
                        "Mettre en veille",
                        "Écran noir · reprendre avec une touche",
                        ControlGlyph::Standby,
                    ),
                    (
                        "Éteindre",
                        "Fermer Z-G OS et Gamescope",
                        ControlGlyph::Power,
                    ),
                ];
                let row_h = 58.0;
                let row_gap = 4.0;
                let panel_w = 372.0;
                let panel_h = pad + title_h + 12.0 + row_h * 2.0 + row_gap + pad;
                let px = clamp_panel_x(centers[focus].x - panel_w * 0.5, panel_w, full);
                let panel = Rect::from_min_size(
                    egui::pos2(px, panel_bottom - panel_h),
                    Vec2::new(panel_w, panel_h),
                );
                let rows_top = panel.top() + pad + title_h + 12.0;
                let row_rects: Vec<Rect> = (0..2)
                    .map(|i| {
                        Rect::from_min_size(
                            egui::pos2(
                                panel.left() + 10.0,
                                rows_top + i as f32 * (row_h + row_gap),
                            ),
                            Vec2::new(panel_w - 20.0, row_h),
                        )
                    })
                    .collect();
                let row_resps: Vec<_> = (0..2)
                    .map(|i| {
                        ui.interact(
                            row_rects[i],
                            ui.id().with(("zos-cc-power-row", i)),
                            Sense::click(),
                        )
                    })
                    .collect();
                if let Some(i) = row_resps.iter().position(|r| r.hovered() || r.clicked()) {
                    if self.control_power_focus != i {
                        self.control_power_focus = i;
                        self.audio.play(Sfx::FocusMove);
                    }
                }
                if let Some(i) = row_resps.iter().position(|r| r.clicked()) {
                    action_power = Some(i);
                }
                paint_cc_panel(painter, panel, a);
                painter.text(
                    egui::pos2(panel.left() + pad, panel.top() + pad + title_h * 0.5),
                    Align2::LEFT_CENTER,
                    title,
                    title_font.clone(),
                    fade(theme::text_primary()),
                );
                for (i, (label, detail, glyph)) in options.iter().enumerate() {
                    let rect = row_rects[i];
                    let selected = self.control_power_focus.min(1) == i;
                    paint_cc_row_bg(painter, rect, selected, a);
                    let ink = if selected {
                        theme::with_opacity(theme::dark_text(), a)
                    } else {
                        fade(theme::text_primary())
                    };
                    let detail_color = if selected {
                        theme::with_opacity(theme::dark_text(), a * 0.62)
                    } else {
                        fade(theme::text_secondary())
                    };
                    icons::paint_control_icon(
                        painter,
                        egui::pos2(rect.left() + 28.0, rect.center().y),
                        22.0,
                        *glyph,
                        ink,
                    );
                    painter.text(
                        egui::pos2(rect.left() + 54.0, rect.center().y - 9.0),
                        Align2::LEFT_CENTER,
                        *label,
                        FontId::proportional(14.08),
                        ink,
                    );
                    painter.text(
                        egui::pos2(rect.left() + 54.0, rect.center().y + 10.0),
                        Align2::LEFT_CENTER,
                        *detail,
                        FontId::proportional(11.52),
                        detail_color,
                    );
                }
            }
            _ => {}
        }

        // --- Barre d'icônes ---
        let diameter = 40.0;
        for i in 0..n {
            let center = centers[i];
            let selected = focus == i;
            let hovered = responses[i].hovered();
            if selected {
                painter.circle_filled(
                    center,
                    diameter * 0.5,
                    rgba(255, 255, 255, (255.0 * a) as u8),
                );
            } else if hovered {
                painter.circle_filled(
                    center,
                    diameter * 0.5,
                    rgba(255, 255, 255, (28.0 * a) as u8),
                );
            }
            let glyph = match i {
                CC_HOME => ControlGlyph::Home,
                CC_DOWNLOADS => ControlGlyph::Downloads,
                CC_ACCOUNT => ControlGlyph::Account,
                CC_SOUND => ControlGlyph::Sound {
                    muted: self.state.muted,
                },
                _ => ControlGlyph::Power,
            };
            let icon_color = if selected {
                rgba(10, 12, 16, (255.0 * a) as u8)
            } else {
                rgba(255, 255, 255, (224.0 * a) as u8)
            };
            icons::paint_control_icon(painter, center, 24.0, glyph, icon_color);
        }
        // Étiquette de l'icône active, au-dessus de la barre.
        painter.text(
            egui::pos2(centers[focus].x, label_cy),
            Align2::CENTER_CENTER,
            CONTROL_ITEMS[focus],
            FontId::proportional(13.44),
            rgba(255, 255, 255, (255.0 * a) as u8),
        );

        // Aide clavier discrète, alignée à droite de la barre.
        let hint = "Flèches  ·  Entrée  ·  Échap";
        let hint_sz = text_size(painter, hint, 11.52);
        let ex = edge_x(w);
        if w - ex - hint_sz.x > centers[n - 1].x + hit * 0.5 + 18.0 {
            painter.text(
                egui::pos2(w - ex, bar_cy),
                Align2::RIGHT_CENTER,
                hint,
                FontId::proportional(11.52),
                rgba(255, 255, 255, (118.0 * a) as u8),
            );
        }

        // --- Actions déclenchées au clic ---
        if let Some(i) = clicked_icon {
            match i {
                CC_HOME => self.close_control(),
                CC_SOUND => self.toggle_mute(),
                _ => {}
            }
        }
        if action_switch_account {
            self.cycle_account();
            ui.ctx().request_repaint();
        }
        if let Some(i) = action_power {
            if i == 0 {
                self.enter_standby(now);
            } else {
                self.quit_requested = true;
            }
            ui.ctx().request_repaint();
        }
    }

    /// Écran de veille : noir profond, horloge discrète, reprise sur n'importe quelle touche.
    fn paint_standby(&mut self, painter: &Painter, full: Rect, now: Instant) {
        let a = self
            .standby_started
            .map(|started| {
                (now.saturating_duration_since(started).as_secs_f32() / 0.45).clamp(0.0, 1.0)
            })
            .unwrap_or(1.0);
        painter.rect_filled(full, CornerRadius::ZERO, Color32::BLACK);
        let cx = full.center().x;
        let cy = full.center().y;
        painter.text(
            egui::pos2(cx, cy - 18.0),
            Align2::CENTER_CENTER,
            &self.state.clock,
            theme::font_light(64.0),
            rgba(255, 255, 255, (64.0 * a) as u8),
        );
        painter.text(
            egui::pos2(cx, cy + 30.0),
            Align2::CENTER_CENTER,
            "Z-G OS · Veille",
            FontId::proportional(14.4),
            rgba(255, 255, 255, (92.0 * a) as u8),
        );
        painter.text(
            egui::pos2(cx, full.bottom() - 48.0),
            Align2::CENTER_CENTER,
            "Appuyez sur une touche pour reprendre",
            FontId::proportional(12.48),
            rgba(255, 255, 255, (58.0 * a) as u8),
        );
    }

    fn paint_launch(
        &mut self,
        ui: &mut egui::Ui,
        painter: &Painter,
        full: Rect,
        now: Instant,
        t: f32,
    ) {
        let elapsed = self
            .launch_started
            .map(|started| now.saturating_duration_since(started).as_secs_f32())
            .unwrap_or(3.0);
        // Bond en avant PS5 : 0,88 → 1,03 (65 %) → 1,0 ; opacité 0,25 → 1.
        let prog = (elapsed / 1.35).clamp(0.0, 1.0);
        let (scale, alpha) = if prog < 0.65 {
            let q = ease_out_cubic(prog / 0.65);
            (0.88 + 0.15 * q, 0.25 + 0.75 * q)
        } else {
            let q = ease_out_cubic((prog - 0.65) / 0.35);
            (1.03 - 0.03 * q, 1.0)
        };
        // `zgLaunch 14s 1s ease-in-out infinite alternate` : l'écran entier « respire »
        // de 1 à 1,06 après la première seconde, en alternance toutes les 14 s.
        let breath = launch_breath_scale(elapsed, self.state.ambient);
        painter.rect_filled(full, CornerRadius::ZERO, Color32::BLACK);
        let art_rect = Rect::from_center_size(full.center(), full.size() * (scale * breath));
        let style = self.current_art();
        let phase = if self.state.ambient {
            (t * 0.35).sin() * 1.4
        } else {
            0.0
        };
        self.paint_background(ui.ctx(), painter, art_rect, now, style, phase, false);
        if alpha < 1.0 {
            painter.rect_filled(
                full,
                CornerRadius::ZERO,
                rgba(0, 0, 0, ((1.0 - alpha) * 255.0).clamp(0.0, 255.0) as u8),
            );
        }
        // Bande de reflet diagonale animée (7 s, « zgLeak »).
        if self.state.ambient {
            let frame = Rect::from_center_size(full.center(), full.size() * breath);
            let clip = painter.with_clip_rect(full);
            let phase_t = (t / 7.0).fract();
            let q = ease_out_cubic((phase_t / 0.6).min(1.0));
            let cx = frame.left() + frame.width() * (-0.5 + 2.0 * q);
            let half = frame.width() * 0.07;
            let skew = frame.height() * 0.30;
            for (spread, a) in [(1.0f32, 10u8), (0.55, 8u8)] {
                let hw = half * spread;
                let pts = vec![
                    egui::pos2(cx - hw + skew, frame.top()),
                    egui::pos2(cx + hw + skew, frame.top()),
                    egui::pos2(cx + hw - skew, frame.bottom()),
                    egui::pos2(cx - hw - skew, frame.bottom()),
                ];
                clip.add(egui::Shape::convex_polygon(
                    pts,
                    rgba(255, 255, 255, a),
                    Stroke::NONE,
                ));
            }
        }
        // « Échap » discret en bas à droite (opacité 0,22 → 0,95 au survol).
        let exit_sz = ghost_pill_size(painter, "Échap", 12.8);
        let exit_rect = Rect::from_min_size(
            egui::pos2(
                full.right() - 22.0 - exit_sz.x,
                full.bottom() - 22.0 - exit_sz.y,
            ),
            exit_sz,
        );
        let exit_resp = ui.interact(exit_rect, ui.id().with("zos-launch-exit"), Sense::click());
        paint_ghost_pill_faded(painter, exit_rect, "Échap", 12.8, exit_resp.hovered());
        if exit_resp.clicked() {
            self.finish_launch();
        }
    }
}

/// Borne horizontale d'un panneau du centre de contrôle (marges d'écran respectées).
fn clamp_panel_x(desired: f32, panel_w: f32, full: Rect) -> f32 {
    let margin = edge_x(full.width());
    desired.clamp(
        full.left() + margin,
        (full.right() - margin - panel_w).max(full.left() + margin),
    )
}

/// Panneau de verre sombre du centre de contrôle (même carte que les menus PS5).
fn paint_cc_panel(painter: &Painter, rect: Rect, alpha: f32) {
    paint_ps5_panel(painter, rect, CornerRadius::same(20), alpha);
}

/// Ligne de panneau : liseré blanc fin et halo discret quand elle est focalisée.
fn paint_cc_row_bg(painter: &Painter, rect: Rect, focused: bool, alpha: f32) {
    if focused {
        if alpha >= 0.999 {
            paint_focus_pill(painter, rect);
        } else {
            let radius = CornerRadius::same(12);
            painter.rect_filled(rect, radius, rgba(246, 248, 252, (243.0 * alpha) as u8));
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, rgba(255, 255, 255, (255.0 * alpha) as u8)),
                StrokeKind::Inside,
            );
        }
    } else {
        painter.rect_filled(
            rect,
            CornerRadius::same(12),
            rgba(255, 255, 255, (8.0 * alpha) as u8),
        );
    }
}

fn ghost_glyph_pill_size(painter: &Painter, label: &str, size: f32) -> Vec2 {
    let s = text_size(painter, label, size);
    Vec2::new(14.0 + 20.0 + 6.0 + s.x + 14.0, (s.y + 12.0).max(27.0))
}

/// Pastille fantôme avec un glyphe PS vectoriel (ex. « ○ Retour aux réglages »).
fn paint_ghost_glyph_pill(
    painter: &Painter,
    rect: Rect,
    glyph: PsGlyph,
    label: &str,
    size: f32,
    hovered: bool,
) {
    let radius = pill_radius(rect.height());
    let fill = if hovered {
        rgba(255, 255, 255, 41)
    } else {
        rgba(255, 255, 255, 18)
    };
    let border = if hovered {
        rgba(255, 255, 255, 107)
    } else {
        rgba(255, 255, 255, 41)
    };
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    let chip = egui::pos2(rect.left() + 14.0 + 10.0, rect.center().y);
    painter.circle_filled(chip, 10.0, rgba(255, 255, 255, 36));
    painter.circle_stroke(chip, 9.5, Stroke::new(1.0, rgba(255, 255, 255, 77)));
    icons::paint_ps_glyph(painter, chip, 20.0, glyph, Color32::WHITE);
    painter.text(
        egui::pos2(rect.left() + 14.0 + 20.0 + 6.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(size),
        theme::text_primary(),
    );
}

/// Texte en deux parties séparées par une flèche vectorielle (« → » absent de la police egui).
fn paint_label_with_arrow_colored(
    painter: &Painter,
    left: f32,
    cy: f32,
    size: f32,
    before: &str,
    after: &str,
    color: Color32,
) {
    let w_before = text_size(painter, before, size).x;
    let gap = size * 0.34;
    let arrow_len = size * 0.72;
    painter.text(
        egui::pos2(left, cy),
        Align2::LEFT_CENTER,
        before,
        FontId::proportional(size),
        color,
    );
    let x0 = left + w_before + gap;
    let x1 = x0 + arrow_len;
    let stroke = Stroke::new((size * 0.115).max(1.2), color);
    painter.line_segment([egui::pos2(x0, cy), egui::pos2(x1, cy)], stroke);
    let head = arrow_len * 0.36;
    painter.line_segment(
        [egui::pos2(x1 - head, cy - head * 0.78), egui::pos2(x1, cy)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(x1 - head, cy + head * 0.78), egui::pos2(x1, cy)],
        stroke,
    );
    painter.text(
        egui::pos2(x1 + gap, cy),
        Align2::LEFT_CENTER,
        after,
        FontId::proportional(size),
        color,
    );
}

/// Variante atténuée du bouton fantôme (bouton « Échap » du lancement).
fn paint_ghost_pill_faded(painter: &Painter, rect: Rect, label: &str, size: f32, hovered: bool) {
    let alpha: f32 = if hovered { 0.95 } else { 0.22 };
    let radius = pill_radius(rect.height());
    painter.rect_filled(
        rect,
        radius,
        rgba(255, 255, 255, (18.0 * alpha).round() as u8),
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, rgba(255, 255, 255, (41.0 * alpha).round() as u8)),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(size),
        rgba(255, 255, 255, (255.0 * alpha).round() as u8),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AudioEngine, SilentAudio};
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct RecordingAudio(Arc<Mutex<Vec<Sfx>>>);

    impl AudioEngine for RecordingAudio {
        fn play(&mut self, sfx: Sfx) {
            self.0.lock().unwrap().push(sfx);
        }

        fn start_bgm(&mut self, _path: &std::path::Path) {}

        fn stop_bgm(&mut self) {}

        fn set_muted(&mut self, _muted: bool) {}

        fn is_muted(&self) -> bool {
            false
        }
    }

    #[test]
    fn sequence_bienvenue_puis_message_connexion() {
        let mut screen = ConsoleScreen::new(Box::new(SilentAudio::default()));
        let now = Instant::now();
        screen.finish_boot(now);
        assert_eq!(screen.state.layer, Layer::Welcome);
        assert_eq!(screen.welcome_progress(now), Some(0.0));
        let mid = screen
            .welcome_progress(now + Duration::from_millis(725))
            .unwrap();
        assert!(mid > 0.4 && mid < 0.6, "progression intermédiaire : {mid}");

        screen.finish_welcome(now + Duration::from_millis(1450));
        assert_eq!(screen.state.layer, Layer::Home);
        assert_eq!(screen.welcome_progress(now), None);
        assert_eq!(screen.toast_text, WELCOME_LOGIN_TOAST);
        assert!(screen.toast_until.is_some());
    }

    #[test]
    fn carrousel_boucle_sans_borner_sa_position_visuelle() {
        let mut screen = ConsoleScreen::new(Box::new(SilentAudio::default()));
        let now = Instant::now();
        let last_game = GAMES.len() - 1;
        screen.state.game_index = last_game;
        screen.carousel_position = last_game as isize;

        // Après le dernier jeu vient l'application « Bibliothèque de jeux », puis le 1er jeu.
        screen.step_carousel(true, 1, now);
        assert!(screen.state.library_app_focus);
        assert_eq!(screen.state.game_index, last_game);
        assert_eq!(screen.carousel_position, GAMES.len() as isize);
        assert_eq!(
            screen.scroll.value(now + Duration::from_secs(1)),
            carousel_scroll_target(GAMES.len() as isize)
        );

        screen.step_carousel(true, 1, now);
        assert!(!screen.state.library_app_focus);
        assert_eq!(screen.state.game_index, 0);
        assert_eq!(screen.carousel_position, GAMES.len() as isize + 1);
        assert_eq!(
            screen.scroll.value(now + Duration::from_secs(1)),
            carousel_scroll_target(GAMES.len() as isize + 1)
        );

        screen.step_carousel(true, -1, now);
        assert!(screen.state.library_app_focus);
        screen.step_carousel(true, -1, now);
        assert_eq!(screen.state.game_index, last_game);
        assert_eq!(screen.carousel_position, last_game as isize);
    }

    #[test]
    fn son_de_bienvenue_ne_rejoue_pas_apres_fermeture_du_jeu() {
        let audio = RecordingAudio::default();
        let played = Arc::clone(&audio.0);
        let mut screen = ConsoleScreen::new(Box::new(audio));
        let now = Instant::now();

        screen.finish_boot(now);
        screen.finish_boot(now);
        screen.finish_welcome(now + Duration::from_millis(1450));
        screen.finish_welcome(now + Duration::from_millis(1450));
        screen.state.layer = Layer::Launch;
        screen.handle(Action::Back, now + Duration::from_secs(2));
        screen.state.layer = Layer::Launch;
        screen.finish_launch();

        assert_eq!(
            *played.lock().unwrap(),
            [Sfx::Welcome, Sfx::Notification, Sfx::Cancel, Sfx::Cancel]
        );
    }

    #[test]
    fn changement_de_jeu_lance_un_fondu_de_heros() {
        let mut screen = ConsoleScreen::new(Box::new(SilentAudio::default()));
        let now = Instant::now();
        screen.state.layer = Layer::Home;
        assert_eq!(screen.current_media().hero, GAMES[0].media.hero);
        screen.handle(Action::Right, now);
        assert_eq!(screen.state.game_index, 1);
        assert_eq!(screen.hero_prev, Some(GAMES[0].media.hero));
        assert!(screen.hero_fade.is_running(now + Duration::from_millis(10)));
        let mid = screen.hero_fade.value(now + Duration::from_millis(100));
        assert!(mid > 0.0 && mid < 1.0, "progression du fondu : {mid}");
        let end = screen.hero_fade.value(now + Duration::from_millis(700));
        assert!((end - 1.0).abs() < 1e-4);
    }

    #[test]
    fn changement_d_onglet_lance_un_fondu_de_heros() {
        let mut screen = ConsoleScreen::new(Box::new(SilentAudio::default()));
        let now = Instant::now();
        screen.state.layer = Layer::Home;
        screen.handle(Action::NextTab, now);
        assert_eq!(screen.state.tab, Tab::Media);
        assert_eq!(screen.hero_prev, Some(GAMES[0].media.hero));
        assert!(screen.hero_fade.is_running(now + Duration::from_millis(10)));
    }

    #[test]
    fn reglages_utilisent_leur_propre_hero_bleu() {
        let mut screen = ConsoleScreen::new(Box::new(SilentAudio::default()));
        let now = Instant::now();
        screen.switch_tab(Tab::Settings, now);
        assert_eq!(screen.current_media().hero, Some(SETTINGS_HERO));
        assert_eq!(screen.current_art().accent, SETTINGS_ART.accent);
        assert_eq!(screen.hero_prev, Some(GAMES[0].media.hero));
    }

    #[test]
    fn centre_de_controle_minimaliste_navigation_et_actions() {
        let mut screen = ConsoleScreen::new(Box::new(SilentAudio::default()));
        let now = Instant::now();
        screen.state.layer = Layer::Home;
        screen.handle(Action::Start, now);
        assert_eq!(screen.state.layer, Layer::Control);
        assert_eq!(screen.control_focus, CC_HOME);

        // Accueil → Téléchargements → Compte : valider change de compte.
        screen.handle(Action::Right, now);
        assert_eq!(screen.control_focus, CC_DOWNLOADS);
        screen.handle(Action::Right, now);
        assert_eq!(screen.control_focus, CC_ACCOUNT);
        assert_eq!(screen.account_value(), "ZeedeFi");
        screen.handle(Action::Accept, now);
        assert_eq!(screen.account_value(), "Invité Console");
        if let Some((section, group, entry)) = screen.account_entry() {
            assert_eq!(screen.entry_value(section, group, entry), "Invité Console");
        }

        // Son : bascule muet directement.
        screen.handle(Action::Right, now);
        assert_eq!(screen.control_focus, CC_SOUND);
        screen.handle(Action::Accept, now);
        assert!(screen.state.muted);

        // Alimentation : haut/bas choisit, valider met en veille ; toute action réveille.
        screen.handle(Action::Right, now);
        assert_eq!(screen.control_focus, CC_POWER);
        assert_eq!(screen.control_power_focus, 0);
        screen.handle(Action::Down, now);
        assert_eq!(screen.control_power_focus, 1);
        screen.handle(Action::Up, now);
        assert_eq!(screen.control_power_focus, 0);
        assert!(!screen.handle(Action::Accept, now));
        assert_eq!(screen.state.layer, Layer::Standby);
        assert!(!screen.handle(Action::Accept, now));
        assert_eq!(screen.state.layer, Layer::Home);
        assert_eq!(screen.standby_started, None);

        // Rouvrir : « Éteindre » demande la fermeture de l'application.
        screen.handle(Action::Start, now);
        assert_eq!(screen.control_focus, CC_HOME);
        for _ in 0..4 {
            screen.handle(Action::Right, now);
        }
        screen.handle(Action::Down, now);
        assert_eq!(screen.control_power_focus, 1);
        assert!(screen.handle(Action::Accept, now));

        // Échap referme le centre de contrôle sans quitter.
        let mut screen = ConsoleScreen::new(Box::new(SilentAudio::default()));
        screen.state.layer = Layer::Home;
        screen.handle(Action::Start, now);
        screen.handle(Action::Right, now);
        screen.handle(Action::Back, now);
        assert_eq!(screen.state.layer, Layer::Home);
    }

    #[test]
    fn application_bibliotheque_s_ouvre_depuis_l_accueil() {
        let mut screen = ConsoleScreen::new(Box::new(SilentAudio::default()));
        let now = Instant::now();
        screen.state.layer = Layer::Home;
        screen.state.tab = Tab::Games;
        screen.state.game_index = 0;
        screen.carousel_position = 0;

        // À gauche du premier jeu : la tuile-application « Bibliothèque de jeux ».
        screen.handle(Action::Left, now);
        assert!(screen.state.library_app_focus);
        assert_eq!(screen.state.layer, Layer::Home);
        assert_eq!(screen.carousel_position, -1);
        screen.handle(Action::Accept, now);
        assert_eq!(screen.state.layer, Layer::Library);
        assert_eq!(screen.state.library_index, 0);
        assert_eq!(screen.current_media().hero, GAMES[0].media.hero);

        // Échap referme l'application et retrouve l'accueil, jeu sélectionné aligné.
        screen.handle(Action::Back, now);
        assert_eq!(screen.state.layer, Layer::Home);
        assert_eq!(screen.state.tab, Tab::Games);
        assert_eq!(screen.state.game_index, 0);
        assert_eq!(screen.carousel_position, 0);
        assert!(!screen.state.library_app_focus);
    }

    #[test]
    fn bibliotheque_navigation_filtres_tri_et_options() {
        let mut screen = ConsoleScreen::new(Box::new(SilentAudio::default()));
        let now = Instant::now();
        screen.state.layer = Layer::Home;
        screen.open_library(now);
        assert_eq!(screen.state.layer, Layer::Library);

        // Grille : droite/gauche change de jeu et lance un fondu de héros.
        screen.handle(Action::Right, now);
        assert_eq!(screen.state.library_index, 1);
        assert_eq!(screen.hero_prev, Some(GAMES[0].media.hero));
        screen.handle(Action::Left, now);
        assert_eq!(screen.state.library_index, 0);

        // Tri : touche T (ou clic) cycle Plus récents → A → Z → Temps de jeu.
        screen.handle(Action::Sort, now);
        assert_eq!(screen.state.library_sort, LibrarySort::Alpha);
        let alpha = screen.library_items();
        assert!(
            alpha
                .windows(2)
                .all(|pair| GAMES[pair[0]].title.to_lowercase()
                    <= GAMES[pair[1]].title.to_lowercase())
        );
        screen.handle(Action::Sort, now);
        assert_eq!(screen.state.library_sort, LibrarySort::Hours);
        screen.handle(Action::Sort, now);
        assert_eq!(screen.state.library_sort, LibrarySort::Recent);

        // Haut depuis la première rangée : focus sur les filtres ; droite change de filtre.
        screen.state.library_index = screen.library_items()[0];
        screen.handle(Action::Up, now);
        assert!(screen.state.library_filter_focus);
        screen.handle(Action::Right, now);
        assert_eq!(screen.state.library_filter, LibraryFilter::Installed);
        assert!(screen
            .library_items()
            .iter()
            .all(|i| screen.game_installed(*i)));
        screen.handle(Action::Back, now);
        assert!(!screen.state.library_filter_focus);
        assert_eq!(screen.state.layer, Layer::Library);

        // Options PS5 du jeu (F / Details) : lancement puis fermeture.
        screen.state.library_index = 0;
        screen.state.library_filter = LibraryFilter::All;
        screen.handle(Action::Details, now);
        let menu = screen.options.expect("menu d'options ouvert");
        assert_eq!(menu.game, 0);
        assert_eq!(menu.focus, 0);
        let entries = game_option_entries(false);
        assert_eq!(
            entries[0],
            (OptionAction::Launch, "Lancer le jeu", OptionGlyph::Play)
        );
        assert!(entries
            .iter()
            .any(|(_, label, _)| *label == "Vérifier les mises à jour"));
        assert!(entries
            .iter()
            .any(|(_, label, _)| *label == "Gérer le contenu du jeu"));
        screen.handle(Action::Down, now);
        assert_eq!(screen.options.unwrap().focus, 1);
        screen.handle(Action::Back, now);
        assert!(screen.options.is_none());

        // Lancer un jeu installé depuis la bibliothèque : retour à la bibliothèque.
        screen.handle(Action::Details, now);
        screen.handle(Action::Accept, now);
        assert_eq!(screen.state.layer, Layer::Launch);
        assert_eq!(screen.state.running_game, Some(0));
        assert_eq!(screen.launch_return, Layer::Library);
        screen.finish_launch();
        assert_eq!(screen.state.layer, Layer::Library);

        // Le jeu en cours propose « Fermer le jeu » en premier.
        screen.handle(Action::Details, now);
        let entries = game_option_entries(true);
        assert_eq!(
            entries[0],
            (OptionAction::Close, "Fermer le jeu", OptionGlyph::Close)
        );
        let closing_now = now + Duration::from_secs(1);
        screen.handle(Action::Accept, closing_now);
        assert_eq!(screen.state.layer, Layer::Closing);
        let mid = screen.closing_progress(closing_now + Duration::from_millis(1000));
        assert!((mid - 0.5).abs() < 0.01, "progression : {mid}");
        screen.finish_closing(closing_now + Duration::from_millis(2000));
        assert_eq!(screen.state.layer, Layer::Library);
        assert_eq!(screen.state.running_game, None);
        assert!(screen.state.status.contains("fermé"));

        // Échap quitte la bibliothèque vers l'accueil.
        screen.handle(Action::Back, closing_now);
        assert_eq!(screen.state.layer, Layer::Home);
    }

    #[test]
    fn ecran_de_fermeture_se_termine_par_action_ou_par_temps() {
        let mut screen = ConsoleScreen::new(Box::new(SilentAudio::default()));
        let now = Instant::now();
        screen.state.layer = Layer::Library;
        screen.state.running_game = Some(1);
        screen.state.library_index = 1;
        screen.start_closing(1, now);
        assert_eq!(screen.state.layer, Layer::Closing);
        assert_eq!(screen.closing_game, Some(1));
        // Toute validation ou Échap referme immédiatement l'écran.
        assert!(!screen.handle(Action::Accept, now + Duration::from_millis(300)));
        assert_eq!(screen.state.layer, Layer::Library);
        assert_eq!(screen.state.running_game, None);
        assert_eq!(screen.closing_game, None);
    }
}
