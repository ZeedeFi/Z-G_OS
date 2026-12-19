//! Gestion du focus à la manette sur une grille d'éléments.

use crate::actions::Action;

/// Focus sur une grille logique. Les déplacements sont bornés : aucun « wrap » surprise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusManager {
    count: usize,
    columns: usize,
    selected: usize,
}

impl FocusManager {
    pub fn new(count: usize, columns: usize) -> Self {
        Self {
            count,
            columns: columns.max(1),
            selected: 0,
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Place directement le focus, en le bornant à la grille.
    pub fn set(&mut self, index: usize) {
        if self.count == 0 {
            self.selected = 0;
        } else {
            self.selected = index.min(self.count - 1);
        }
    }

    /// Applique une direction et renvoie `true` si la sélection a changé.
    pub fn apply(&mut self, action: Action) -> bool {
        if self.count == 0 {
            return false;
        }
        let before = self.selected;
        match action {
            Action::Up if self.selected >= self.columns => self.selected -= self.columns,
            Action::Down if self.selected + self.columns < self.count => {
                self.selected += self.columns;
            }
            Action::Down => self.selected = self.count - 1,
            Action::Left if self.selected % self.columns != 0 => self.selected -= 1,
            Action::Right
                if self.selected + 1 < self.count && (self.selected + 1) % self.columns != 0 =>
            {
                self.selected += 1;
            }
            _ => {}
        }
        self.selected != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grille_deux_colonnes() {
        let mut f = FocusManager::new(6, 2);
        assert_eq!(f.selected(), 0);
        assert!(f.apply(Action::Right));
        assert_eq!(f.selected(), 1);
        assert!(f.apply(Action::Down));
        assert_eq!(f.selected(), 3);
        assert!(f.apply(Action::Up));
        assert_eq!(f.selected(), 1);
        assert!(f.apply(Action::Left));
        assert_eq!(f.selected(), 0);
        assert!(!f.apply(Action::Left), "bord gauche : aucun changement");
        assert!(!f.apply(Action::Up), "bord haut : aucun changement");
    }

    #[test]
    fn liste_simple_sans_deplacement_horizontal() {
        let mut f = FocusManager::new(4, 1);
        assert!(!f.apply(Action::Left));
        assert!(!f.apply(Action::Right));
        assert!(f.apply(Action::Down));
        assert_eq!(f.selected(), 1);
        f.set(99);
        assert_eq!(f.selected(), 3);
    }

    #[test]
    fn grille_vide_reste_inerte() {
        let mut f = FocusManager::new(0, 2);
        assert!(!f.apply(Action::Down));
        assert_eq!(f.selected(), 0);
    }
}
