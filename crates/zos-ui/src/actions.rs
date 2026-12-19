//! Actions abstraites produites par la manette.
//!
//! Aucune dépendance vers egui ici : cette couche traduit uniquement les événements `gilrs`
//! en intentions navigables par l'interface.

use gilrs::Button;

/// Intention utilisateur, indépendante du périphérique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    /// Bouton A / South : valider l'élément focalisé.
    Accept,
    /// Bouton B / East : revenir en arrière, fermer un panneau.
    Back,
    /// Bouton Start : ouvrir/fermer le menu ou le clavier selon l'écran.
    Start,
    /// Épaule droite : onglet suivant (R1 dans le concept).
    NextTab,
    /// Épaule gauche : onglet précédent (L1 dans le concept).
    PrevTab,
    /// Bouton □ : détails / configuration Lutris.
    Details,
    /// Bouton △ : bascule audio du concept.
    Mute,
    /// Touche T / stick droit : change l'ordre de tri de la bibliothèque.
    Sort,
    /// Sortie demandée depuis un menu (pas un bouton physique).
    Quit,
}

/// Traduit un bouton `gilrs` en action. Les boutons non mappés sont ignorés.
pub fn action_from_button(button: Button) -> Option<Action> {
    match button {
        Button::DPadUp => Some(Action::Up),
        Button::DPadDown => Some(Action::Down),
        Button::DPadLeft => Some(Action::Left),
        Button::DPadRight => Some(Action::Right),
        Button::South => Some(Action::Accept),
        Button::East => Some(Action::Back),
        Button::Start => Some(Action::Start),
        Button::RightTrigger => Some(Action::NextTab),
        Button::LeftTrigger => Some(Action::PrevTab),
        Button::West => Some(Action::Details),
        // Concept premium : △ ouvre le centre de contrôle, Select bascule le son.
        Button::North => Some(Action::Start),
        Button::Select => Some(Action::Mute),
        Button::RightThumb => Some(Action::Sort),
        _ => None,
    }
}

/// Traduit un événement `gilrs`, en ignorant les relâchements et les axes (déjà convertis
/// en boutons D-pad par le filtre de `gilrs`).
pub fn action_from_gilrs(event: &gilrs::Event) -> Option<Action> {
    match event.event {
        gilrs::EventType::ButtonPressed(button, _) => action_from_button(button),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boutons_principaux_sont_traduits() {
        assert_eq!(action_from_button(Button::South), Some(Action::Accept));
        assert_eq!(action_from_button(Button::East), Some(Action::Back));
        assert_eq!(action_from_button(Button::Start), Some(Action::Start));
        assert_eq!(action_from_button(Button::DPadUp), Some(Action::Up));
        assert_eq!(action_from_button(Button::DPadDown), Some(Action::Down));
        assert_eq!(action_from_button(Button::DPadLeft), Some(Action::Left));
        assert_eq!(action_from_button(Button::DPadRight), Some(Action::Right));
    }

    #[test]
    fn boutons_du_concept_sont_traduits() {
        assert_eq!(action_from_button(Button::North), Some(Action::Start));
        assert_eq!(action_from_button(Button::Select), Some(Action::Mute));
        assert_eq!(action_from_button(Button::West), Some(Action::Details));
        assert_eq!(
            action_from_button(Button::RightTrigger),
            Some(Action::NextTab)
        );
        assert_eq!(
            action_from_button(Button::LeftTrigger),
            Some(Action::PrevTab)
        );
        assert_eq!(action_from_button(Button::RightThumb), Some(Action::Sort));
        assert_eq!(action_from_button(Button::Unknown), None);
    }
}
