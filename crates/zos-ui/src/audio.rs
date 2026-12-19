//! Moteur audio du prototype Z-G OS UI.
//!
//! Les assets sont intégrés au binaire via `include_bytes!` : le compilateur les retrouve
//! sans recherche à l'exécution. Les noms de variantes correspondent à l'utilité de chaque son.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, Mutex};

use rodio::{ChannelCount, Decoder, OutputStream, OutputStreamBuilder, Sink, Source};

/// Musique de fond à 65 %.
const BGM_VOLUME: f32 = 0.65;
/// Effets, navigation et sons système à 80 %.
const SFX_VOLUME: f32 = 0.80;
/// Son de fête (animation de bienvenue) à 60 %, plus discret que les effets.
const WELCOME_VOLUME: f32 = 0.60;
const SFX_TARGET_PEAK: f32 = 0.708;
const SFX_MAX_GAIN: f32 = 24.0;
/// Tous les WAV d'effets embarqués sont mono 48 kHz ; le mixer les adapte à la sortie.
const SFX_CHANNELS: ChannelCount = 1;
const SFX_SAMPLE_RATE: u32 = 48_000;

/// Clé d'un asset : adresse et taille des octets intégrés (identifient l'asset sans copie).
type SfxKey = (usize, usize);
/// Échantillons pré-décodés, normalisés et prêts à jouer.
type DecodedSfx = (u16, u32, Arc<[f32]>);
type SfxCache = HashMap<SfxKey, DecodedSfx>;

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

    /// Gain appliqué au son (la musique a son propre volume sur le sink BGM).
    pub fn volume(self) -> f32 {
        match self {
            Sfx::BgmHome => BGM_VOLUME,
            Sfx::Welcome => WELCOME_VOLUME,
            _ => SFX_VOLUME,
        }
    }
}

/// Son actuellement joué par la voix unique des effets.
struct VoiceBuffer {
    samples: Arc<[f32]>,
    volume: f32,
}

#[derive(Default)]
struct VoiceState {
    current: Option<VoiceBuffer>,
    position: usize,
    muted: bool,
}

/// Voix unique des effets, sur le modèle des interfaces PS3/PS4/PS5 : un nouveau son coupe
/// immédiatement celui en cours. On évite ainsi l'empilement des sons et les résidus quand on
/// parcourt rapidement le carrousel. Tant qu'aucun son n'est en cours, la voix émet du silence.
#[derive(Clone, Default)]
struct SfxVoice {
    state: Arc<Mutex<VoiceState>>,
}

impl SfxVoice {
    fn new() -> Self {
        Self::default()
    }

    fn play(&self, samples: Arc<[f32]>, volume: f32) {
        let mut state = self.state.lock().unwrap();
        state.current = Some(VoiceBuffer { samples, volume });
        state.position = 0;
    }

    fn set_muted(&self, muted: bool) {
        let mut state = self.state.lock().unwrap();
        state.muted = muted;
        if muted {
            state.current = None;
            state.position = 0;
        }
    }
}

impl Iterator for SfxVoice {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let mut state = self.state.lock().unwrap();
        if state.muted {
            return Some(0.0);
        }
        let Some(voice) = state.current.as_ref() else {
            return Some(0.0);
        };
        let sample = voice.samples.get(state.position).copied();
        let volume = voice.volume;
        let length = voice.samples.len();
        match sample {
            Some(sample) => {
                state.position += 1;
                if state.position >= length {
                    state.current = None;
                    state.position = 0;
                }
                Some(sample * volume)
            }
            None => {
                state.current = None;
                state.position = 0;
                Some(0.0)
            }
        }
    }
}

impl Source for SfxVoice {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        SFX_CHANNELS
    }

    fn sample_rate(&self) -> u32 {
        SFX_SAMPLE_RATE
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        None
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

/// Moteur rodio : la voix des effets et le sink de la musique sont ajoutés au mixer d'un seul
/// flux de sortie, afin de ne pas ouvrir plusieurs périphériques audio.
pub struct RodioAudio {
    _output: Option<OutputStream>,
    voice: SfxVoice,
    sfx_samples: SfxCache,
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
                    voice: SfxVoice::new(),
                    sfx_samples: HashMap::new(),
                    bgm: None,
                    muted: false,
                };
            }
        };

        let voice = SfxVoice::new();
        output.mixer().add(voice.clone());
        let (bgm, bgm_output) = Sink::new();
        output.mixer().add(bgm_output);
        let sfx_samples = Self::load_sfx_samples();

        Self {
            _output: Some(output),
            voice,
            sfx_samples,
            bgm: Some(bgm),
            muted: false,
        }
    }

    fn load_sfx_samples() -> SfxCache {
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
                    if channels != SFX_CHANNELS || sample_rate != SFX_SAMPLE_RATE {
                        eprintln!(
                            "Z-G OS UI : effet audio au format inattendu ({sfx:?}) : {channels} canaux, {sample_rate} Hz"
                        );
                        continue;
                    }
                    let mut data: Vec<f32> = decoder.collect();
                    normalize_sfx(&mut data);
                    samples.insert(key, (channels, sample_rate, Arc::from(data)));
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
        let asset = sfx.asset();
        let key = (asset.as_ptr() as usize, asset.len());
        if let Some((_, _, samples)) = self.sfx_samples.get(&key) {
            self.voice.play(samples.clone(), sfx.volume());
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
        self.voice.set_muted(muted);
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

    #[test]
    fn tous_les_effets_sont_mono_48_khz() {
        for sfx in ALL_SFX {
            if sfx.is_bgm() {
                continue;
            }
            let decoder =
                Decoder::new(Cursor::new(sfx.asset())).unwrap_or_else(|e| panic!("{sfx:?}: {e}"));
            assert_eq!(decoder.channels(), SFX_CHANNELS, "canaux de {sfx:?}");
            assert_eq!(
                decoder.sample_rate(),
                SFX_SAMPLE_RATE,
                "fréquence de {sfx:?}"
            );
        }
    }

    #[test]
    fn un_nouveau_son_coupe_immediatement_le_precedent() {
        let voice = SfxVoice::new();
        voice.play(Arc::from([0.5f32, 0.5, 0.5, 0.5]), 1.0);
        let mut sortie = voice.clone();
        assert_eq!(sortie.next(), Some(0.5));

        // Le deuxième son remplace le premier sans attendre sa fin.
        voice.play(Arc::from([-0.25f32, -0.25]), 0.8);
        assert!((sortie.next().unwrap() - -0.2).abs() < 1e-6);
        assert!((sortie.next().unwrap() - -0.2).abs() < 1e-6);
        // Puis silence : aucun résidu de l'ancien son ni du nouveau.
        assert_eq!(sortie.next(), Some(0.0));
        assert_eq!(sortie.next(), Some(0.0));
    }

    #[test]
    fn le_mode_muet_coupe_la_sortie_des_effets() {
        let voice = SfxVoice::new();
        voice.play(Arc::from([0.5f32, 0.5]), 1.0);
        let mut sortie = voice.clone();
        assert_eq!(sortie.next(), Some(0.5));
        voice.set_muted(true);
        assert_eq!(sortie.next(), Some(0.0));
        assert_eq!(sortie.next(), Some(0.0));
    }

    #[test]
    fn mixage_attendu_musique_et_effets() {
        assert_eq!(BGM_VOLUME, 0.65);
        assert_eq!(SFX_VOLUME, 0.80);
        assert_eq!(WELCOME_VOLUME, 0.60);
        assert_eq!(Sfx::FocusMove.volume(), 0.80);
        assert_eq!(Sfx::Confirm.volume(), 0.80);
        assert_eq!(Sfx::Notification.volume(), 0.80);
        assert_eq!(Sfx::Error.volume(), 0.80);
        assert_eq!(Sfx::Welcome.volume(), 0.60);
    }
}
