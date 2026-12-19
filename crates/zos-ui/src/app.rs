//! Application eframe : pont entre les messages manette et l'écran de console.

use std::sync::mpsc::Receiver;
use std::time::Instant;

use eframe::egui::{self, Key, Modifiers, ViewportCommand};
use eframe::App;

use crate::actions::Action;
use crate::audio::RodioAudio;
use crate::console::ConsoleScreen;
use crate::input::InputMessage;
use crate::shot::ShotPlan;

/// Application Z-G OS UI dans Gamescope.
pub struct ZosApp {
    input_rx: Receiver<InputMessage>,
    console: ConsoleScreen,
    closing: bool,
    shot: Option<ShotPlan>,
    shot_prepared: bool,
}

impl ZosApp {
    pub fn new(input_rx: Receiver<InputMessage>) -> Self {
        Self {
            input_rx,
            console: ConsoleScreen::new(Box::new(RodioAudio::new())),
            closing: false,
            shot: ShotPlan::from_env(),
            shot_prepared: false,
        }
    }
}

/// Traduit les touches du clavier en actions de navigation, comme la manette.
///
/// Flèches : naviguer · Entrée/Espace : valider · Échap/Retour arrière : revenir ·
/// Q/E ou Page préc./suiv. : onglets · F : détails Lutris · M : son ·
/// Tab ou C : centre de contrôle · Ctrl+Q : quitter.
fn action_from_key(key: Key, modifiers: Modifiers) -> Option<Action> {
    if modifiers.command && key == Key::Q {
        return Some(Action::Quit);
    }
    match key {
        Key::ArrowUp => Some(Action::Up),
        Key::ArrowDown => Some(Action::Down),
        Key::ArrowLeft => Some(Action::Left),
        Key::ArrowRight => Some(Action::Right),
        Key::Enter | Key::Space => Some(Action::Accept),
        Key::Escape | Key::Backspace => Some(Action::Back),
        Key::Tab | Key::C => Some(Action::Start),
        Key::Q | Key::PageUp => Some(Action::PrevTab),
        Key::E | Key::PageDown => Some(Action::NextTab),
        Key::F => Some(Action::Details),
        Key::M => Some(Action::Mute),
        _ => None,
    }
}

impl App for ZosApp {
    fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let mut changed = false;
        // Événements clavier (appui simple, sans répétition automatique) : même chemin que la manette.
        let key_actions: Vec<Action> = ctx.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } => action_from_key(*key, *modifiers),
                    _ => None,
                })
                .collect()
        });
        if self.shot.is_none() {
            for action in key_actions {
                changed = true;
                if self.console.handle(action, now) {
                    self.closing = true;
                }
            }
            while let Ok(message) = self.input_rx.try_recv() {
                changed = true;
                match message {
                    InputMessage::Action(action) => {
                        if self.console.handle(action, now) {
                            self.closing = true;
                        }
                    }
                    InputMessage::Gamepad(name) => {
                        self.console.state_mut().status = format!("Manette : {name}");
                    }
                    InputMessage::Error(message) => {
                        self.console.state_mut().status = message;
                    }
                }
            }
        }

        if self.closing {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        if changed {
            // Rendu événementiel : aucun repaint continu, aucun GPU sollicité au repos.
            ctx.request_repaint();
        }

        if let Some(shot) = &mut self.shot {
            if !self.shot_prepared {
                self.console.prepare_scene(shot.scene());
                self.shot_prepared = true;
            }
            shot.tick(ctx);
        }

        self.console.ui(ctx);

        if self.console.take_quit_request() {
            self.closing = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        if let Some(shot) = &mut self.shot {
            if shot.drain(ctx) {
                self.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clavier_traduit_les_actions_de_navigation() {
        let none = Modifiers::NONE;
        assert_eq!(action_from_key(Key::ArrowUp, none), Some(Action::Up));
        assert_eq!(action_from_key(Key::ArrowDown, none), Some(Action::Down));
        assert_eq!(action_from_key(Key::ArrowLeft, none), Some(Action::Left));
        assert_eq!(action_from_key(Key::ArrowRight, none), Some(Action::Right));
        assert_eq!(action_from_key(Key::Enter, none), Some(Action::Accept));
        assert_eq!(action_from_key(Key::Space, none), Some(Action::Accept));
        assert_eq!(action_from_key(Key::Escape, none), Some(Action::Back));
        assert_eq!(action_from_key(Key::Backspace, none), Some(Action::Back));
        assert_eq!(action_from_key(Key::Q, none), Some(Action::PrevTab));
        assert_eq!(action_from_key(Key::E, none), Some(Action::NextTab));
        assert_eq!(action_from_key(Key::Tab, none), Some(Action::Start));
        assert_eq!(action_from_key(Key::F, none), Some(Action::Details));
        assert_eq!(action_from_key(Key::M, none), Some(Action::Mute));
        let ctrl = Modifiers {
            command: true,
            ..Modifiers::NONE
        };
        assert_eq!(action_from_key(Key::Q, ctrl), Some(Action::Quit));
        assert_eq!(action_from_key(Key::Z, none), None);
    }
}
