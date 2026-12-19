//! Moteur audio du prototype Z-G OS UI.
//!
//! Les assets sont intégrés au binaire via `include_bytes!` : le compilateur les retrouve
//! sans recherche à l'exécution. Les noms de variantes correspondent à l'utilité de chaque son.

use std::io::Cursor;
use std::path::Path;

use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink};

/// Musique de fond de l'accueil (OGG Vorbis, 10:56).
pub const BGM_HOME: &[u8] = include_bytes!("../assets/audio/bgm_home.ogg");
pub const FOCUS_MOVE: &[u8] = include_bytes!("../assets/audio/sfx_focus_move.wav");
pub const KEYBOARD_FOCUS: &[u8] = include_bytes!("../assets/audio/sfx_keyboard_focus.wav");
pub const TEXT_INPUT: &[u8] = include_bytes!("../assets/audio/sfx_text_input.wav");
pub const BACKSPACE: &[u8] = include_bytes!("../assets/audio/sfx_backspace.wav");
pub const CONFIRM: &[u8] = include_bytes!("../assets/audio/sfx_confirm.wav");
pub const DIALOG_NO: &[u8] = include_bytes!("../assets/audio/sfx_dialog_no.wav");
pub const DIALOG_NEUTRAL: &[u8] = include_bytes!("../assets/audio/sfx_dialog_neutral.wav");
pub const DIALOG_OPEN: &[u8] = include_bytes!("../assets/audio/sfx_open_dialog.wav");
pub const DIALOG_ERROR: &[u8] = include_bytes!("../assets/audio/sfx_open_error_dialog.wav");
pub const ERROR: &[u8] = include_bytes!("../assets/audio/sfx_error.wav");
pub const ERROR_TOAST: &[u8] = include_bytes!("../assets/audio/sfx_error_toast.wav");
pub const INFO_TOAST: &[u8] = include_bytes!("../assets/audio/sfx_info_toast.wav");
pub const OPEN_HOME: &[u8] = include_bytes!("../assets/audio/sfx_open_home.wav");
pub const OPEN_CONTROL_CENTER: &[u8] =
    include_bytes!("../assets/audio/sfx_open_control_center.wav");
pub const CLOSE_CONTROL_CENTER: &[u8] =
    include_bytes!("../assets/audio/sfx_close_control_center.wav");
pub const OPEN_OPTION_MENU: &[u8] = include_bytes!("../assets/audio/sfx_open_option_menu.wav");
pub const CLOSE_OPTION_MENU: &[u8] = include_bytes!("../assets/audio/sfx_close_option_menu.wav");
pub const OPEN_OSK: &[u8] = include_bytes!("../assets/audio/sfx_open_osk.wav");
pub const PASS_CODE: &[u8] = include_bytes!("../assets/audio/sfx_pass_code.wav");
pub const CHANGE_PANEL: &[u8] = include_bytes!("../assets/audio/sfx_change_panel.wav");
pub const CHANGE_PANEL_ALT: &[u8] = include_bytes!("../assets/audio/sfx_change_panel_alt.wav");
pub const CHANGE_SPACE: &[u8] = include_bytes!("../assets/audio/sfx_change_space.wav");
pub const SWITCH_ON: &[u8] = include_bytes!("../assets/audio/sfx_switch_on.wav");
pub const SWITCH_OFF: &[u8] = include_bytes!("../assets/audio/sfx_switch_off.wav");
pub const SLIDER: &[u8] = include_bytes!("../assets/audio/sfx_slider.wav");
pub const SCREENSHOT: &[u8] = include_bytes!("../assets/audio/sfx_screenshot.wav");
pub const AGENT_WAKE: &[u8] = include_bytes!("../assets/audio/sfx_agent_wake.wav");
pub const AGENT_UTTERANCE: &[u8] = include_bytes!("../assets/audio/sfx_agent_utterance.wav");
pub const AGENT_NO_RESULTS: &[u8] = include_bytes!("../assets/audio/sfx_agent_no_results.wav");
pub const FACE_RECOGNITION: &[u8] = include_bytes!("../assets/audio/sfx_face_recognition.wav");
pub const LOGOUT: &[u8] = include_bytes!("../assets/audio/sfx_logout.wav");
pub const ERROR_TEXT_BOX: &[u8] = include_bytes!("../assets/audio/sfx_error_text_box.wav");

/// Sons identifiés par leur utilité. Les six premières variantes sont celles utilisées par
/// l'écran console ; les autres sont prêtes pour le concept définitif.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sfx {
    // Sons utilisés par le squelette
    Move,
    Tick,
    Confirm,
    Back,
    Open,
    Launch,
    // Bibliothèque complète du concept
    BgmHome,
    FocusMove,
    KeyboardFocus,
    TextInput,
    Backspace,
    DialogNo,
    DialogNeutral,
    DialogOpen,
    DialogError,
    Error,
    ErrorToast,
    InfoToast,
    OpenHome,
    OpenControlCenter,
    CloseControlCenter,
    OpenOptionMenu,
    CloseOptionMenu,
    OpenOsk,
    PassCode,
    ChangePanel,
    ChangePanelAlt,
    ChangeSpace,
    SwitchOn,
    SwitchOff,
    Slider,
    Screenshot,
    AgentWake,
    AgentUtterance,
    AgentNoResults,
    FaceRecognition,
    Logout,
    ErrorTextBox,
}

impl Sfx {
    /// Octets du son intégré au binaire.
    pub fn asset(self) -> &'static [u8] {
        match self {
            Sfx::Move | Sfx::FocusMove => FOCUS_MOVE,
            Sfx::Tick | Sfx::Slider => SLIDER,
            Sfx::Confirm | Sfx::Launch => CONFIRM,
            Sfx::Back | Sfx::DialogNo => DIALOG_NO,
            Sfx::Open | Sfx::DialogOpen => DIALOG_OPEN,
            Sfx::BgmHome => BGM_HOME,
            Sfx::KeyboardFocus => KEYBOARD_FOCUS,
            Sfx::TextInput => TEXT_INPUT,
            Sfx::Backspace => BACKSPACE,
            Sfx::DialogNeutral => DIALOG_NEUTRAL,
            Sfx::DialogError => DIALOG_ERROR,
            Sfx::Error => ERROR,
            Sfx::ErrorToast => ERROR_TOAST,
            Sfx::InfoToast => INFO_TOAST,
            Sfx::OpenHome => OPEN_HOME,
            Sfx::OpenControlCenter => OPEN_CONTROL_CENTER,
            Sfx::CloseControlCenter => CLOSE_CONTROL_CENTER,
            Sfx::OpenOptionMenu => OPEN_OPTION_MENU,
            Sfx::CloseOptionMenu => CLOSE_OPTION_MENU,
            Sfx::OpenOsk => OPEN_OSK,
            Sfx::PassCode => PASS_CODE,
            Sfx::ChangePanel => CHANGE_PANEL,
            Sfx::ChangePanelAlt => CHANGE_PANEL_ALT,
            Sfx::ChangeSpace => CHANGE_SPACE,
            Sfx::SwitchOn => SWITCH_ON,
            Sfx::SwitchOff => SWITCH_OFF,
            Sfx::Screenshot => SCREENSHOT,
            Sfx::AgentWake => AGENT_WAKE,
            Sfx::AgentUtterance => AGENT_UTTERANCE,
            Sfx::AgentNoResults => AGENT_NO_RESULTS,
            Sfx::FaceRecognition => FACE_RECOGNITION,
            Sfx::Logout => LOGOUT,
            Sfx::ErrorTextBox => ERROR_TEXT_BOX,
        }
    }

    pub fn is_bgm(self) -> bool {
        matches!(self, Sfx::BgmHome)
    }
}

/// Moteur audio abstrait, indépendant d'egui et de la sortie système.
pub trait AudioEngine: Send {
    fn play(&mut self, sfx: Sfx);
    fn start_bgm(&mut self, path: &Path);
    fn stop_bgm(&mut self);
    fn set_muted(&mut self, muted: bool);
    fn is_muted(&self) -> bool;
}

/// Moteur silencieux, utilisé si aucun périphérique de sortie n'est disponible.
#[derive(Default)]
pub struct SilentAudio {
    muted: bool,
}

impl AudioEngine for SilentAudio {
    fn play(&mut self, _sfx: Sfx) {}
    fn start_bgm(&mut self, _path: &Path) {}
    fn stop_bgm(&mut self) {}
    fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }
    fn is_muted(&self) -> bool {
        self.muted
    }
}

/// Moteur rodio : les deux sinks (effets et musique) sont ajoutés au mixer d'un seul flux de
/// sortie, afin de ne pas ouvrir plusieurs périphériques audio.
pub struct RodioAudio {
    _output: Option<OutputStream>,
    sfx: Option<Sink>,
    bgm: Option<Sink>,
    muted: bool,
}

impl Default for RodioAudio {
    fn default() -> Self {
        Self::new()
    }
}

impl RodioAudio {
    pub fn new() -> Self {
        let Ok(output) = OutputStreamBuilder::open_default_stream() else {
            return Self {
                _output: None,
                sfx: None,
                bgm: None,
                muted: false,
            };
        };
        let (sfx, sfx_output) = Sink::new();
        output.mixer().add(sfx_output);
        let (bgm, bgm_output) = Sink::new();
        output.mixer().add(bgm_output);
        Self {
            _output: Some(output),
            sfx: Some(sfx),
            bgm: Some(bgm),
            muted: false,
        }
    }

    fn volume() -> f32 {
        1.0
    }
}

impl AudioEngine for RodioAudio {
    fn play(&mut self, sfx: Sfx) {
        if self.muted || sfx.is_bgm() {
            return;
        }
        let Some(sink) = &self.sfx else {
            return;
        };
        if let Ok(decoder) = Decoder::new(Cursor::new(sfx.asset())) {
            sink.append(decoder);
        }
    }

    fn start_bgm(&mut self, _path: &Path) {
        let Some(sink) = &self.bgm else {
            return;
        };
        sink.clear();
        if let Ok(decoder) = Decoder::new_looped(Cursor::new(BGM_HOME)) {
            sink.append(decoder);
        }
        sink.set_volume(if self.muted { 0.0 } else { Self::volume() });
        sink.play();
    }

    fn stop_bgm(&mut self) {
        if let Some(sink) = &self.bgm {
            sink.stop();
        }
    }

    fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        let volume = if muted { 0.0 } else { Self::volume() };
        if let Some(sink) = &self.sfx {
            sink.set_volume(volume);
        }
        if let Some(sink) = &self.bgm {
            sink.set_volume(volume);
        }
    }

    fn is_muted(&self) -> bool {
        self.muted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_sont_integres_au_binaire() {
        assert_eq!(&BGM_HOME[..4], b"OggS", "BGM au format OGG");
        assert_eq!(&CONFIRM[..4], b"RIFF", "SFX au format WAV");
    }

    #[test]
    fn chaque_utilite_a_un_asset() {
        for sfx in [
            Sfx::FocusMove,
            Sfx::Backspace,
            Sfx::DialogNo,
            Sfx::OpenControlCenter,
            Sfx::Screenshot,
            Sfx::Logout,
        ] {
            assert!(!sfx.asset().is_empty());
        }
    }

    #[test]
    fn moteur_silentieux_conserve_le_mode_muet() {
        let mut audio = SilentAudio::default();
        assert!(!audio.is_muted());
        audio.set_muted(true);
        assert!(audio.is_muted());
        audio.play(Sfx::Confirm);
    }
}
