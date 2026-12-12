//! Sécurité : niveaux d'accès, anti-rejeu, contrôle d'horodatage.
//!
//! Non implémenté à cette étape : authentification de session et chiffrement des messages
//! (prévus à l'étape suivante, avec validation de la dépendance cryptographique).

/// Niveaux d'accès, du moins privilégié au plus privilégié (l'ordre des variantes compte).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AccessLevel {
    Public,
    User,
    Privileged,
}

/// Vrai si un appelant de niveau `caller` peut exécuter une opération exigeant `required`.
pub fn authorize(caller: AccessLevel, required: AccessLevel) -> bool {
    caller >= required
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityError {
    /// Numéro de séquence déjà vu, ou trop ancien pour la fenêtre.
    Replay,
    /// Horodatage hors de la fenêtre tolérée.
    Timestamp,
}

/// Vérifie qu'un horodatage est à moins de `max_skew` secondes de `now`.
pub fn check_timestamp(now: u64, ts: u64, max_skew: u64) -> Result<(), SecurityError> {
    if ts > now.saturating_add(max_skew) || now > ts.saturating_add(max_skew) {
        Err(SecurityError::Timestamp)
    } else {
        Ok(())
    }
}

/// Anti-rejeu par fenêtre glissante de 64 numéros de séquence.
#[derive(Debug, Default)]
pub struct ReplayGuard {
    highest: Option<u64>,
    /// Bit `i` à 1 : la séquence `highest - i` a déjà été acceptée.
    seen: u64,
}

impl ReplayGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Accepte une séquence nouvelle et la mémorise ; refuse les doublons et les séquences trop anciennes.
    pub fn accept(&mut self, seq: u64) -> Result<(), SecurityError> {
        match self.highest {
            None => {
                self.highest = Some(seq);
                self.seen = 1;
                Ok(())
            }
            Some(h) if seq > h => {
                let shift = seq - h;
                self.seen = if shift >= 64 { 0 } else { self.seen << shift };
                self.seen |= 1;
                self.highest = Some(seq);
                Ok(())
            }
            Some(h) => {
                let diff = h - seq;
                if diff >= 64 {
                    return Err(SecurityError::Replay);
                }
                let bit = 1u64 << diff;
                if self.seen & bit != 0 {
                    return Err(SecurityError::Replay);
                }
                self.seen |= bit;
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn niveaux_ordonnes() {
        assert!(authorize(AccessLevel::Privileged, AccessLevel::User));
        assert!(authorize(AccessLevel::User, AccessLevel::User));
        assert!(!authorize(AccessLevel::User, AccessLevel::Privileged));
        assert!(!authorize(AccessLevel::Public, AccessLevel::User));
    }

    #[test]
    fn rejette_le_doublon() {
        let mut g = ReplayGuard::new();
        assert!(g.accept(5).is_ok());
        assert_eq!(g.accept(5), Err(SecurityError::Replay));
    }

    #[test]
    fn accepte_les_séquences_désordonnées_dans_la_fenêtre() {
        let mut g = ReplayGuard::new();
        assert!(g.accept(10).is_ok());
        assert!(g.accept(8).is_ok());
        assert!(g.accept(9).is_ok());
        assert_eq!(g.accept(9), Err(SecurityError::Replay));
    }

    #[test]
    fn rejette_les_séquences_trop_anciennes() {
        let mut g = ReplayGuard::new();
        assert!(g.accept(100).is_ok());
        assert_eq!(g.accept(100 - 64), Err(SecurityError::Replay));
        assert!(g.accept(100 - 63).is_ok());
    }

    #[test]
    fn grand_saut_vide_la_fenetre() {
        let mut g = ReplayGuard::new();
        assert!(g.accept(1).is_ok());
        assert!(g.accept(1_000).is_ok());
        assert_eq!(g.accept(1), Err(SecurityError::Replay));
    }

    #[test]
    fn horodatage_dans_la_fenetre() {
        assert!(check_timestamp(1000, 1000, 30).is_ok());
        assert!(check_timestamp(1000, 975, 30).is_ok());
        assert_eq!(
            check_timestamp(1000, 960, 30),
            Err(SecurityError::Timestamp)
        );
        assert_eq!(
            check_timestamp(1000, 1031, 30),
            Err(SecurityError::Timestamp)
        );
    }
}
