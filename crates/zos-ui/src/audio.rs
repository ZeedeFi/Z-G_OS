//! Moteur audio du prototype Z-G OS UI.
//!
//! Les assets sont intégrés au binaire via `include_bytes!` : le compilateur les retrouve
//! sans recherche à l'exécution. Les noms de variantes correspondent à l'utilité de chaque son.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, Mutex};

use rodio::source::UniformSourceIterator;
use rodio::{ChannelCount, Decoder, OutputStream, OutputStreamBuilder, Sink, Source};

/// Musique de fond à 65 %.
const BGM_VOLUME: f32 = 0.65;
/// Effets, navigation et sons système à 80 %.
const SFX_VOLUME: f32 = 0.80;
/// Son de fête (animation de bienvenue) à 60 %, plus discret que les effets.
const WELCOME_VOLUME: f32 = 0.60;
const SFX_TARGET_PEAK: f32 = 0.708;
const SFX_MAX_GAIN: f32 = 24.0;
/// Les effets sont pré-convertis en mono 48 kHz pour la voix unique : les WAV fournis
/// peuvent être stéréo et en 44,1 kHz ou 48 kHz, le mixage s'adapte à la sortie.
const SFX_CHANNELS: ChannelCount = 1;
const SFX_SAMPLE_RATE: u32 = 48_000;

/// Clé d'un asset : adresse et taille des octets intégrés (identifient l'asset sans copie).
type SfxKey = (usize, usize);
/// Échantillons pré-décodés, normalisés et prêts à jouer.
type DecodedSfx = (u16, u32, Arc<[f32]>);
type SfxCache = HashMap<SfxKey, DecodedSfx>;

/// Musique de fond de l'accueil (FLAC sans perte 16 bits / 44,1 kHz, 10:56).
pub const BGM_HOME: &[u8] = include_bytes!("../assets/audio/bgm_home.flac");
/// Navigation générale (souris, flèches, manette).
pub const FOCUS_MOVE: &[u8] = include_bytes!("../assets/audio/deck_ui_navigation.wav");
/// Navigation secondaire / focus clavier (fourni identique à la navigation).
pub const MISC_10: &[u8] = include_bytes!("../assets/audio/deck_ui_misc_10.wav");
/// Saisie de caractères dans le clavier virtuel.
pub const TYPING: &[u8] = include_bytes!("../assets/audio/deck_ui_typing.wav");
/// Validation / confirmation (OK).
pub const CONFIRM: &[u8] =
    include_bytes!("../assets/audio/deck_ui_default_activation_and_confirmation_or_ok.wav");
/// Lancement d'un jeu.
pub const LAUNCH_GAME: &[u8] = include_bytes!("../assets/audio/deck_ui_launch_game.wav");
/// Sortie / retour en arrière (quitter un détail de jeu).
pub const CANCEL: &[u8] = include_bytes!("../assets/audio/deck_ui_out_of_game_detail.wav");
/// Fermeture d'une fenêtre modale / d'un menu d'options.
pub const CLOSE_MODAL: &[u8] = include_bytes!("../assets/audio/deck_ui_hide_back_modal.wav");
/// Ouverture d'un détail de jeu / information neutre.
pub const INTO_GAME_DETAIL: &[u8] = include_bytes!("../assets/audio/deck_ui_into_game_detail.wav");
/// Ouverture d'une fenêtre modale / du centre de contrôle.
pub const SHOW_MODAL: &[u8] = include_bytes!("../assets/audio/deck_ui_show_modal.wav");
/// Ouverture d'un panneau latéral (section de réglages, tiroir, application).
pub const SIDE_MENU_FLY_IN: &[u8] = include_bytes!("../assets/audio/deck_ui_side_menu_fly_in.wav");
/// Changement d'onglet par clic.
pub const TAB_TRANSITION: &[u8] = include_bytes!("../assets/audio/deck_ui_tab_transition_01.wav");
/// Changement d'onglet suivant (gâchette/bouton suivant).
pub const BUMPER_END: &[u8] = include_bytes!("../assets/audio/deck_ui_bumper_end.wav");
/// Changement d'onglet précédent (gâchette/bouton précédent).
pub const BUMPER_END_02: &[u8] = include_bytes!("../assets/audio/deck_ui_bumper_end_02.wav");
/// Toast d'installation / succès.
pub const ACHIEVEMENT_TOAST: &[u8] =
    include_bytes!("../assets/audio/deck_ui_achievement_toast.wav");
/// Toast système / notification.
pub const MESSAGE_TOAST: &[u8] = include_bytes!("../assets/audio/deck_ui_message_toast.wav");
/// Son de fête de l'animation de bienvenue.
pub const WELCOME: &[u8] = include_bytes!("../assets/audio/bienvenu.wav");
/// Fermeture du centre de contrôle.
pub const CLOSE_CONTROL_CENTER: &[u8] = include_bytes!("../assets/audio/controlecenter ferme.wav");
/// Interrupteur activé.
pub const SWITCH_ON: &[u8] = include_bytes!("../assets/audio/deck_ui_switch_toggle_on.wav");
/// Interrupteur désactivé.
pub const SWITCH_OFF: &[u8] = include_bytes!("../assets/audio/deck_ui_switch_toggle_off.wav");
/// Curseur vers le haut / option précédente.
pub const SLIDER_UP: &[u8] = include_bytes!("../assets/audio/deck_ui_slider_up.wav");
/// Curseur vers le bas / option suivante.
pub const SLIDER_DOWN: &[u8] = include_bytes!("../assets/audio/deck_ui_slider_down.wav");

/// Effets disponibles et rôles réellement utilisés par l'écran console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sfx {
    Confirm,
    Launch,
    BgmHome,
    FocusMove,
    KeyboardFocus,
    Typing,
    Cancel,
    DialogNeutral,
    Notification,
    AchievementToast,
    Welcome,
    OpenControlCenter,
    CloseControlCenter,
    OpenOptionMenu,
    CloseOptionMenu,
    ChangePanel,
    ChangePanelAlt,
    TabNext,
    TabPrev,
    SwitchOn,
    SwitchOff,
    SliderUp,
    SliderDown,
}

const ALL_SFX: &[Sfx] = &[
    Sfx::Confirm,
    Sfx::Launch,
    Sfx::FocusMove,
    Sfx::KeyboardFocus,
    Sfx::Typing,
    Sfx::Cancel,
    Sfx::DialogNeutral,
    Sfx::Notification,
    Sfx::AchievementToast,
    Sfx::Welcome,
    Sfx::OpenControlCenter,
    Sfx::CloseControlCenter,
    Sfx::OpenOptionMenu,
    Sfx::CloseOptionMenu,
    Sfx::ChangePanel,
    Sfx::ChangePanelAlt,
    Sfx::TabNext,
    Sfx::TabPrev,
    Sfx::SwitchOn,
    Sfx::SwitchOff,
    Sfx::SliderUp,
    Sfx::SliderDown,
];

impl Sfx {
    /// Octets du son intégré au binaire.
    pub fn asset(self) -> &'static [u8] {
        match self {
            Sfx::Confirm => CONFIRM,
            Sfx::Launch => LAUNCH_GAME,
            Sfx::BgmHome => BGM_HOME,
            Sfx::FocusMove => FOCUS_MOVE,
            Sfx::KeyboardFocus => MISC_10,
            Sfx::Typing => TYPING,
            Sfx::Cancel => CANCEL,
            Sfx::DialogNeutral => INTO_GAME_DETAIL,
            Sfx::Notification => MESSAGE_TOAST,
            Sfx::AchievementToast => ACHIEVEMENT_TOAST,
            Sfx::Welcome => WELCOME,
            Sfx::OpenControlCenter | Sfx::OpenOptionMenu => SHOW_MODAL,
            Sfx::CloseControlCenter => CLOSE_CONTROL_CENTER,
            Sfx::CloseOptionMenu => CLOSE_MODAL,
            Sfx::ChangePanel => TAB_TRANSITION,
            Sfx::ChangePanelAlt => SIDE_MENU_FLY_IN,
            Sfx::TabNext => BUMPER_END,
            Sfx::TabPrev => BUMPER_END_02,
            Sfx::SwitchOn => SWITCH_ON,
            Sfx::SwitchOff => SWITCH_OFF,
            Sfx::SliderUp => SLIDER_UP,
            Sfx::SliderDown => SLIDER_DOWN,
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
                    // Les WAV fournis sont stéréo (44,1 ou 48 kHz) : on les ramène au format
                    // interne de la voix unique (mono 48 kHz), puis on normalise le pic.
                    let converted =
                        UniformSourceIterator::new(decoder, SFX_CHANNELS, SFX_SAMPLE_RATE);
                    let mut data: Vec<f32> = converted.collect();
                    normalize_sfx(&mut data);
                    samples.insert(key, (SFX_CHANNELS, SFX_SAMPLE_RATE, Arc::from(data)));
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
            Sfx::Typing,
            Sfx::Cancel,
            Sfx::DialogNeutral,
            Sfx::OpenOptionMenu,
            Sfx::Welcome,
            Sfx::OpenControlCenter,
            Sfx::CloseControlCenter,
            Sfx::Notification,
            Sfx::AchievementToast,
            Sfx::Launch,
            Sfx::TabNext,
            Sfx::TabPrev,
            Sfx::SliderUp,
            Sfx::SliderDown,
        ] {
            assert!(!sfx.asset().is_empty());
        }
    }

    #[test]
    fn actions_ui_distinctes_utilisent_des_assets_distincts() {
        assert_ne!(Sfx::FocusMove.asset(), Sfx::Confirm.asset());
        assert_ne!(Sfx::Cancel.asset(), Sfx::Confirm.asset());
        assert_ne!(Sfx::Welcome.asset(), Sfx::Notification.asset());
        assert_ne!(Sfx::ChangePanel.asset(), Sfx::OpenOptionMenu.asset());
        assert_ne!(Sfx::OpenOptionMenu.asset(), Sfx::CloseOptionMenu.asset());
        assert_ne!(
            Sfx::OpenControlCenter.asset(),
            Sfx::CloseControlCenter.asset()
        );
        assert_ne!(Sfx::Notification.asset(), Sfx::AchievementToast.asset());
        assert_ne!(Sfx::TabNext.asset(), Sfx::TabPrev.asset());
        assert_ne!(Sfx::SwitchOn.asset(), Sfx::SwitchOff.asset());
        assert_ne!(Sfx::SliderUp.asset(), Sfx::SliderDown.asset());
        // Le pack fournit `misc_10` identique octet pour octet à `navigation`.
        assert_eq!(Sfx::KeyboardFocus.asset(), Sfx::FocusMove.asset());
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
    fn tous_les_effets_sont_convertis_en_mono_48_khz() {
        for sfx in ALL_SFX {
            if sfx.is_bgm() {
                continue;
            }
            let decoder =
                Decoder::new(Cursor::new(sfx.asset())).unwrap_or_else(|e| panic!("{sfx:?}: {e}"));
            // Les WAV du pack sont stéréo 44,1 ou 48 kHz : le mixeur les ramène au format
            // interne mono 48 kHz de la voix unique.
            let mut converted = UniformSourceIterator::new(decoder, SFX_CHANNELS, SFX_SAMPLE_RATE);
            assert_eq!(converted.channels(), SFX_CHANNELS, "canaux de {sfx:?}");
            assert_eq!(
                converted.sample_rate(),
                SFX_SAMPLE_RATE,
                "fréquence de {sfx:?}"
            );
            assert!(converted.next().is_some(), "effet vide : {sfx:?}");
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
        assert_eq!(Sfx::AchievementToast.volume(), 0.80);
        assert_eq!(Sfx::Welcome.volume(), 0.60);
    }
}
