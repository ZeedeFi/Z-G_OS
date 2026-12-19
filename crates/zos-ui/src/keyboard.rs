//! Clavier virtuel contrôlable à la manette.
//!
//! L'architecture sépare la disposition (`KeyboardLayout`) du contrôle du focus, afin de
//! pouvoir introduire plus tard une disposition inspirée de l'interface PS5 sans toucher
//! au moteur de navigation.

use crate::actions::Action;
use crate::focus::FocusManager;

/// Une touche du clavier virtuel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Space,
    Backspace,
    Enter,
    Close,
}

impl Key {
    pub fn label(self) -> String {
        match self {
            Key::Char(c) => c.to_string().to_uppercase(),
            Key::Space => "ESPACE".to_owned(),
            Key::Backspace => "⌫".to_owned(),
            Key::Enter => "ENTRÉE".to_owned(),
            Key::Close => "FERMER".to_owned(),
        }
    }
}

/// Disposition de clavier. Une disposition PS5 pourra implémenter ce trait plus tard.
pub trait KeyboardLayout: Send + Sync {
    fn name(&self) -> &'static str;
    fn rows(&self) -> Vec<Vec<Key>>;
}

/// Disposition QWERTY compacte, suffisante pour le premier prototype.
pub struct QwertyLayout;

impl KeyboardLayout for QwertyLayout {
    fn name(&self) -> &'static str {
        "qwerty-compact"
    }

    fn rows(&self) -> Vec<Vec<Key>> {
        vec![
            "1234567890".chars().map(Key::Char).collect(),
            "qwertyuiop".chars().map(Key::Char).collect(),
            "asdfghjkl".chars().map(Key::Char).collect(),
            "zxcvbnm".chars().map(Key::Char).collect(),
            vec![Key::Space, Key::Backspace, Key::Enter, Key::Close],
        ]
    }
}

/// Clavier virtuel générique : un focus, un tampon de texte, aucune dépendance UI.
pub struct VirtualKeyboard<L: KeyboardLayout> {
    layout: L,
    rows: Vec<Vec<Key>>,
    focus: FocusManager,
    text: String,
    open: bool,
}

impl<L: KeyboardLayout> VirtualKeyboard<L> {
    pub fn new(layout: L) -> Self {
        let rows = layout.rows();
        let count: usize = rows.iter().map(Vec::len).sum();
        // Le focus parcourt les lignes ; on utilise une grille assez large pour accepter
        // la ligne la plus longue, puis on borne la colonne à chaque ligne.
        let columns = rows.iter().map(Vec::len).max().unwrap_or(1);
        Self {
            layout,
            rows,
            focus: FocusManager::new(count.max(1), columns),
            text: String::new(),
            open: false,
        }
    }

    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn layout_name(&self) -> &'static str {
        self.layout.name()
    }

    pub fn rows(&self) -> &[Vec<Key>] {
        &self.rows
    }

    pub fn focus(&self) -> (usize, usize) {
        // Le FocusManager indexe de façon linéaire ; on reconstruit (ligne, colonne).
        let mut remaining = self.focus.selected();
        for (row_index, row) in self.rows.iter().enumerate() {
            if remaining < row.len() {
                return (row_index, remaining);
            }
            remaining -= row.len();
        }
        (0, 0)
    }

    /// Place le focus sur une touche précise (utile pour les tests et la souris).
    pub fn set_focus(&mut self, row: usize, col: usize) {
        if row >= self.rows.len() {
            return;
        }
        let mut index = 0;
        for previous in &self.rows[..row] {
            index += previous.len();
        }
        index += col.min(self.rows[row].len().saturating_sub(1));
        self.focus.set(index);
    }

    fn key_at_focus(&self) -> Option<Key> {
        let (row, col) = self.focus();
        self.rows.get(row)?.get(col).copied()
    }

    fn move_focus(&mut self, d_row: isize, d_col: isize) -> bool {
        let (row, col) = self.focus();
        let new_row =
            (row as isize + d_row).clamp(0, self.rows.len().saturating_sub(1) as isize) as usize;
        let new_col = (col as isize + d_col)
            .clamp(0, self.rows[new_row].len().saturating_sub(1) as isize)
            as usize;
        let before = self.focus();
        self.set_focus(new_row, new_col);
        self.focus() != before
    }

    /// Traite une action et renvoie `true` si l'état a changé (donc si un repaint est utile).
    pub fn handle(&mut self, action: Action) -> bool {
        if !self.open {
            return false;
        }
        match action {
            Action::Up => self.move_focus(-1, 0),
            Action::Down => self.move_focus(1, 0),
            Action::Left => self.move_focus(0, -1),
            Action::Right => self.move_focus(0, 1),
            Action::Back | Action::Start => {
                self.close();
                true
            }
            Action::Accept => match self.key_at_focus() {
                Some(Key::Char(c)) => {
                    self.text.push(c);
                    true
                }
                Some(Key::Space) => {
                    self.text.push(' ');
                    true
                }
                Some(Key::Backspace) => {
                    self.text.pop();
                    true
                }
                Some(Key::Enter) | Some(Key::Close) => {
                    self.close();
                    true
                }
                None => false,
            },
            // Les actions de navigation entre onglets, détails et son n'ont pas de sens
            // dans le clavier virtuel du squelette.
            Action::NextTab
            | Action::PrevTab
            | Action::Details
            | Action::Sort
            | Action::Mute
            | Action::Quit => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disposition_qwerty_est_complete() {
        let kb = VirtualKeyboard::new(QwertyLayout);
        assert_eq!(kb.rows().len(), 5);
        assert_eq!(kb.layout_name(), "qwerty-compact");
        assert!(!kb.is_open());
    }

    #[test]
    fn navigation_et_saisie() {
        let mut kb = VirtualKeyboard::new(QwertyLayout);
        kb.open();
        assert!(kb.handle(Action::Accept));
        assert_eq!(kb.text(), "1");
        assert!(kb.handle(Action::Down));
        assert_eq!(kb.focus(), (1, 0));
        assert!(kb.handle(Action::Accept));
        assert_eq!(kb.text(), "1q");
        assert!(kb.handle(Action::Back));
        assert!(!kb.is_open());
        assert!(!kb.handle(Action::Accept), "fermé : aucune action");
    }

    #[test]
    fn retour_arriere_efface_une_caractere() {
        let mut kb = VirtualKeyboard::new(QwertyLayout);
        kb.open();
        kb.handle(Action::Accept);
        kb.set_focus(4, 1);
        assert_eq!(kb.key_at_focus(), Some(Key::Backspace));
        assert!(kb.handle(Action::Accept));
        assert_eq!(kb.text(), "");
    }
}
