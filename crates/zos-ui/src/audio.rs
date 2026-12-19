//! Moteur audio du prototype Z-G OS UI.
//!
//! Les assets sont intégrés au binaire via `include_bytes!` : le compilateur les retrouve
//! sans recherche à l'exécution. Les noms de variantes correspondent à l'utilité de chaque son.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

use rodio::{buffer::SamplesBuffer, Decoder, OutputStream, OutputStreamBuilder, Sink, Source};

const BGM_VOLUME: f32 = 0.75;
const SFX_VOLUME: f32 = 1.0;
const SFX_TARGET_PEAK: f32 = 0.708;
const SFX_MAX_GAIN: f32 = 24.0;

/// Musique de fond de l'accueil (FLAC sans perte 16 bits / 44,1 kHz, 10:56).
pub const BGM_HOME: &[u8] = include_bytes!("../assets/audio/bgm_home.flac");
pub const FOCUS_MOVE: &[u8] = include_bytes!("../assets/audio/sfx_focus_move.wav");
pub const KEYBOARD_FOCUS: &[u8] = include_bytes!("../assets/audio/sfx_keyboard_focus.wav");
pub const CONFIRM: &[u8] = include_bytes!("../assets/audio/sfx_confirm.wav");
pub const CANCEL: &[u8] = include_bytes!("../assets/audio/sfx_cancel.wav");
pub const DIALOG_POPUP: &[u8] = include_bytes!("../assets/audio/sfx_dialog_popup.wav");
pub const DIALOG_ERROR: &[u8] = include_bytes!("../assets/audio/sfx_open_error_dialog.wav");
pub const ERROR: &[u8] = include_bytes!("../assets/audio/sfx_error.wav");
pub const ERROR_TOAST: &[u8] = include_bytes!("../assets/audio/sfx_error_toast.wav");
pub const NOTIFICATION: &[u8] = include_bytes!("../assets/audio/sfx_notification.wav");
pub const WELCOME: &[u8] = include_bytes!("../assets/audio/sfx_welcome.wav");
pub const OPEN_CONTROL_CENTER: &[u8] =
    include_bytes!("../assets/audio/sfx_open_control_center.wav");
pub const CLOSE_CONTROL_CENTER: &[u8] =
    include_bytes!("../assets/audio/sfx_close_control_center.wav");
pub const ERROR_TEXT_BOX: &[u8] = include_bytes!("../assets/audio/sfx_error_text_box.wav");
pub const SWITCH_ON: &[u8] = include_bytes!("../assets/audio/sfx_switch_on.wav");
pub const SWITCH_OFF: &[u8] = include_bytes!("../assets/audio/sfx_switch_off.wav");
pub const SLIDER: &[u8] = include_bytes!("../assets/audio/sfx_slider.wav");

/// Effets disponibles et rôles réellement utilisés par l'écran console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sfx {
    Confirm,
    Launch,
    BgmHome,
    FocusMove,
    KeyboardFocus,
    Cancel,
    DialogNeutral,
    DialogOpen,
    DialogError,
    Error,
    ErrorToast,
    Notification,
    Welcome,
    OpenControlCenter,
    CloseControlCenter,
    OpenOptionMenu,
    CloseOptionMenu,
    ChangePanel,
    ChangePanelAlt,
    SwitchOn,
    SwitchOff,
    Slider,
    ErrorTextBox,
}

const ALL_SFX: &[Sfx] = &[
    Sfx::Confirm,
    Sfx::Launch,
    Sfx::FocusMove,
    Sfx::KeyboardFocus,
    Sfx::Cancel,
    Sfx::DialogNeutral,
    Sfx::DialogOpen,
    Sfx::DialogError,
    Sfx::Error,
    Sfx::ErrorToast,
    Sfx::Notification,
    Sfx::Welcome,
    Sfx::OpenControlCenter,
    Sfx::CloseControlCenter,
    Sfx::OpenOptionMenu,
    Sfx::CloseOptionMenu,
    Sfx::ChangePanel,
    Sfx::ChangePanelAlt,
    Sfx::SwitchOn,
    Sfx::SwitchOff,
    Sfx::Slider,
    Sfx::ErrorTextBox,
];

impl Sfx {
    /// Octets du son intégré au binaire.
    pub fn asset(self) -> &'static [u8] {
        match self {
            Sfx::FocusMove | Sfx::ChangePanel | Sfx::ChangePanelAlt => FOCUS_MOVE,
            Sfx::Slider => SLIDER,
            Sfx::Confirm | Sfx::Launch => CONFIRM,
            Sfx::Cancel | Sfx::CloseOptionMenu => CANCEL,
            Sfx::DialogOpen | Sfx::OpenOptionMenu => DIALOG_POPUP,
            Sfx::BgmHome => BGM_HOME,
            Sfx::KeyboardFocus => KEYBOARD_FOCUS,
            Sfx::DialogNeutral => CONFIRM,
            Sfx::DialogError => DIALOG_ERROR,
            Sfx::Error => ERROR,
            Sfx::ErrorToast => ERROR_TOAST,
            Sfx::Notification => NOTIFICATION,
            Sfx::Welcome => WELCOME,
            Sfx::OpenControlCenter => OPEN_CONTROL_CENTER,
            Sfx::CloseControlCenter => CLOSE_CONTROL_CENTER,
            Sfx::SwitchOn => SWITCH_ON,
            Sfx::SwitchOff => SWITCH_OFF,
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
    sfx: Vec<Sink>,
    sfx_samples: HashMap<(usize, usize), (u16, u32, Vec<f32>)>,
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
        let output = match OutputStreamBuilder::open_default_stream() {
            Ok(output) => output,
            Err(error) => {
                eprintln!("Z-G OS UI : sortie audio indisponible : {error}");
                return Self {
                    _output: None,
                    sfx: Vec::new(),
                    sfx_samples: HashMap::new(),
                    bgm: None,
                    muted: false,
                };
            }
        };

        let sfx = (0..4)
            .map(|_| {
                let (sink, source) = Sink::new();
                output.mixer().add(source);
                sink.set_volume(SFX_VOLUME);
                sink
            })
            .collect();
        let (bgm, bgm_output) = Sink::new();
        output.mixer().add(bgm_output);
        let sfx_samples = Self::load_sfx_samples();

        Self {
            _output: Some(output),
            sfx,
            sfx_samples,
            bgm: Some(bgm),
            muted: false,
        }
    }

    fn load_sfx_samples() -> HashMap<(usize, usize), (u16, u32, Vec<f32>)> {
        let mut samples = HashMap::new();
        for sfx in ALL_SFX {
            let asset = sfx.asset();
            let key = (asset.as_ptr() as usize, asset.len());
            if samples.contains_key(&key) {
                continue;
            }
            match Decoder::new(Cursor::new(asset)) {
                Ok(decoder) => {
                    let channels = decoder.channels();
                    let sample_rate = decoder.sample_rate();
                    let mut data: Vec<f32> = decoder.collect();
                    normalize_sfx(&mut data);
                    samples.insert(key, (channels, sample_rate, data));
                }
                Err(error) => {
                    eprintln!("Z-G OS UI : effet audio illisible ({sfx:?}) : {error}");
                }
            }
        }
        samples
    }
}

impl AudioEngine for RodioAudio {
    fn play(&mut self, sfx: Sfx) {
        if self.muted || sfx.is_bgm() {
            return;
        }
        let Some(sink) = self
            .sfx
            .iter()
            .find(|sink| sink.empty())
            .or_else(|| self.sfx.iter().min_by_key(|sink| sink.len()))
        else {
            return;
        };
        let asset = sfx.asset();
        let key = (asset.as_ptr() as usize, asset.len());
        if let Some((channels, sample_rate, samples)) = self.sfx_samples.get(&key) {
            sink.append(SamplesBuffer::new(*channels, *sample_rate, samples.clone()));
        }
    }

    fn start_bgm(&mut self, _path: &Path) {
        let Some(sink) = &self.bgm else {
            return;
        };
        if sink.empty() {
            match Decoder::new_looped(Cursor::new(BGM_HOME)) {
                Ok(decoder) => sink.append(decoder),
                Err(error) => {
                    eprintln!("Z-G OS UI : musique de fond illisible : {error}");
                    return;
                }
            }
        }
        sink.set_volume(if self.muted { 0.0 } else { BGM_VOLUME });
        sink.play();
    }

    fn stop_bgm(&mut self) {
        if let Some(sink) = &self.bgm {
            sink.pause();
        }
    }

    fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        let sfx_volume = if muted { 0.0 } else { SFX_VOLUME };
        for sink in &self.sfx {
            sink.set_volume(sfx_volume);
        }
        if let Some(sink) = &self.bgm {
            sink.set_volume(if muted { 0.0 } else { BGM_VOLUME });
        }
    }

    fn is_muted(&self) -> bool {
        self.muted
    }
}

fn normalize_sfx(samples: &mut [f32]) {
    let peak = samples
        .iter()
        .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    if peak == 0.0 {
        return;
    }
    let gain = (SFX_TARGET_PEAK / peak).min(SFX_MAX_GAIN);
    for sample in samples {
        *sample = (*sample * gain).clamp(-1.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_sont_integres_au_binaire() {
        assert_eq!(&BGM_HOME[..4], b"fLaC", "BGM au format FLAC");
        assert_eq!(&CONFIRM[..4], b"RIFF", "SFX au format WAV");
        let mut bgm = Decoder::new_looped(Cursor::new(BGM_HOME)).expect("BGM FLAC lisible");
        assert!(bgm.next().is_some());
    }

    #[test]
    fn chaque_utilite_a_un_asset() {
        for sfx in [
            Sfx::FocusMove,
            Sfx::KeyboardFocus,
            Sfx::Cancel,
            Sfx::DialogOpen,
            Sfx::Welcome,
            Sfx::OpenControlCenter,
            Sfx::CloseControlCenter,
            Sfx::Notification,
            Sfx::ErrorTextBox,
        ] {
            assert!(!sfx.asset().is_empty());
        }
    }

    #[test]
    fn actions_ui_distinctes_utilisent_des_assets_distincts() {
        assert_ne!(Sfx::FocusMove.asset(), Sfx::Confirm.asset());
        assert_ne!(Sfx::FocusMove.asset(), Sfx::KeyboardFocus.asset());
        assert_ne!(Sfx::Cancel.asset(), Sfx::Confirm.asset());
        assert_ne!(Sfx::Welcome.asset(), Sfx::Notification.asset());
        assert_ne!(Sfx::ChangePanel.asset(), Sfx::OpenOptionMenu.asset());
        assert_ne!(
            Sfx::OpenControlCenter.asset(),
            Sfx::CloseControlCenter.asset()
        );
    }

    #[test]
    fn moteur_silentieux_conserve_le_mode_muet() {
        let mut audio = SilentAudio::default();
        assert!(!audio.is_muted());
        audio.set_muted(true);
        assert!(audio.is_muted());
        audio.play(Sfx::Confirm);
    }

    #[test]
    fn normalisation_rend_un_effet_faible_audible_sans_ecretage() {
        let mut samples = [0.04, -0.04, 0.0];
        normalize_sfx(&mut samples);
        assert!((samples[0].abs() - SFX_TARGET_PEAK).abs() < 1e-5);
        assert!(samples.iter().all(|sample| sample.abs() <= 1.0));
    }

    #[test]
    fn normalisation_limite_le_gain_pour_les_effets_tres_faibles() {
        let mut samples = [0.001, -0.001];
        normalize_sfx(&mut samples);
        assert!((samples[0].abs() - SFX_MAX_GAIN * 0.001).abs() < 1e-5);
    }

    #[test]
    fn tous_les_effets_sont_predecodes_et_normalises_une_fois() {
        let samples = RodioAudio::load_sfx_samples();
        for sfx in ALL_SFX {
            let asset = sfx.asset();
            let key = (asset.as_ptr() as usize, asset.len());
            let (_, _, decoded) = samples
                .get(&key)
                .unwrap_or_else(|| panic!("effet non pré-décodé : {sfx:?}"));
            assert!(!decoded.is_empty(), "effet vide : {sfx:?}");
            assert!(decoded
                .iter()
                .all(|sample| sample.abs() <= SFX_TARGET_PEAK + 1e-4));
        }
    }
}
