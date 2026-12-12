//! Types communs de Z-OS_API.

/// Vérifie qu'un identifiant ACS respecte la règle : 8 caractères, A-Z et 0-9.
pub fn is_valid_acs_id(id: &str) -> bool {
    id.len() == 8
        && id
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepte_un_identifiant_valide() {
        assert!(is_valid_acs_id("AB12CD34"));
    }

    #[test]
    fn rejette_les_identifiants_invalides() {
        assert!(!is_valid_acs_id("ab12cd34")); // minuscules
        assert!(!is_valid_acs_id("AB12CD3")); // 7 caractères
        assert!(!is_valid_acs_id("AB12CD345")); // 9 caractères
        assert!(!is_valid_acs_id("AB-2CD34")); // caractère interdit
        assert!(!is_valid_acs_id(""));
    }
}
