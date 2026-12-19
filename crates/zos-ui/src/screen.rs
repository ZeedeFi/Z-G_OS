//! Écran d'accueil de démonstration, entièrement navigable à la manette.

use eframe::egui::{self, Color32};

use crate::actions::Action;
use crate::focus::FocusManager;
use crate::keyboard::{QwertyLayout, VirtualKeyboard};

const MENU: &[&str] = &[
    "Bibliothèque",
    "Lancer un jeu",
    "Configuration",
    "Options système",
    "Clavier virtuel",
    "Quitter",
];

/// Écran d'accueil du prototype.
pub struct HomeScreen {
    focus: FocusManager,
    keyboard: VirtualKeyboard<QwertyLayout>,
    status: String,
}

impl Default for HomeScreen {
    fn default() -> Self {
        Self {
            focus: FocusManager::new(MENU.len(), 2),
            keyboard: VirtualKeyboard::new(QwertyLayout),
            status: "Manette non détectée".to_owned(),
        }
    }
}

impl HomeScreen {
    pub fn set_gamepad(&mut self, name: &str) {
        self.status = format!("Manette : {name}");
    }

    pub fn set_error(&mut self, message: &str) {
        self.status = message.to_owned();
    }

    /// Traite une action. Renvoie `true` si l'application doit se fermer.
    pub fn handle(&mut self, action: Action) -> bool {
        if self.keyboard.is_open() {
            if matches!(action, Action::Back | Action::Start) {
                self.keyboard.close();
                self.status = "Clavier fermé".to_owned();
                return false;
            }
            self.keyboard.handle(action);
            return false;
        }

        match action {
            Action::Up | Action::Down | Action::Left | Action::Right => {
                self.focus.apply(action);
            }
            Action::Accept => match self.focus.selected() {
                4 => {
                    self.keyboard.open();
                    self.status = "Clavier virtuel ouvert".to_owned();
                }
                5 => return true,
                index => {
                    self.status = format!("Sélection : {}", MENU[index]);
                }
            },
            Action::Back => {
                self.status = "Retour".to_owned();
            }
            Action::Start => {
                self.keyboard.open();
                self.status = "Clavier virtuel ouvert".to_owned();
            }
            Action::Quit => return true,
            Action::NextTab | Action::PrevTab | Action::Details | Action::Sort | Action::Mute => {
                self.status = "Action réservée à la console".to_owned();
            }
        }
        false
    }

    /// Dessine l'écran. Aucune animation continue : l'appelant ne demande un repaint
    /// que lorsqu'une action a modifié l'état.
    pub fn ui(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(48.0);
                ui.heading(egui::RichText::new("Z-G OS").size(44.0).strong());
                ui.label("Prototype Gamescope — interface contrôlable à la manette");
                ui.add_space(32.0);
            });

            if self.keyboard.is_open() {
                self.keyboard_ui(ui);
            } else {
                self.menu_ui(ui);
            }

            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.label(&self.status);
                ui.label("D-pad : naviguer • A : valider • B : retour • Start : clavier");
            });
        });
    }

    fn menu_ui(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            for (row_index, chunk) in MENU.chunks(2).enumerate() {
                ui.horizontal(|ui| {
                    for (col_index, label) in chunk.iter().enumerate() {
                        let index = row_index * 2 + col_index;
                        let focused = index == self.focus.selected();
                        let fill = if focused {
                            Color32::from_rgb(35, 90, 160)
                        } else {
                            Color32::from_gray(38)
                        };
                        let button =
                            egui::Button::new(egui::RichText::new(*label).size(20.0).strong())
                                .fill(fill)
                                .min_size(egui::vec2(220.0, 58.0));
                        ui.add(button);
                    }
                });
                ui.add_space(10.0);
            }
        });
    }

    fn keyboard_ui(&mut self, ui: &mut egui::Ui) {
        let (focus_row, focus_col) = self.keyboard.focus();
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("Clavier virtuel").size(24.0).strong());
            ui.label(self.keyboard.layout_name());
            ui.add_space(8.0);
            ui.label(egui::RichText::new(self.keyboard.text()).size(20.0));
            ui.add_space(16.0);

            for (row_index, row) in self.keyboard.rows().iter().enumerate() {
                ui.horizontal(|ui| {
                    for (col_index, key) in row.iter().enumerate() {
                        let focused = row_index == focus_row && col_index == focus_col;
                        let fill = if focused {
                            Color32::from_rgb(35, 90, 160)
                        } else {
                            Color32::from_gray(38)
                        };
                        let button = egui::Button::new(key.label())
                            .fill(fill)
                            .min_size(egui::vec2(64.0, 52.0));
                        ui.add(button);
                    }
                });
            }
            ui.add_space(12.0);
            ui.label("A : saisir • B / Start : fermer");
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_du_menu_sans_sortie_inattendue() {
        let mut screen = HomeScreen::default();
        assert!(!screen.handle(Action::Down));
        assert_eq!(screen.focus.selected(), 2);
        assert!(!screen.handle(Action::Right));
        assert_eq!(screen.focus.selected(), 3);
    }

    #[test]
    fn ouverture_et_fermeture_du_clavier() {
        let mut screen = HomeScreen::default();
        assert!(!screen.handle(Action::Start));
        assert!(screen.keyboard.is_open());
        assert!(!screen.handle(Action::Accept));
        assert_eq!(screen.keyboard.text(), "1");
        assert!(!screen.handle(Action::Back));
        assert!(!screen.keyboard.is_open());
    }
}
