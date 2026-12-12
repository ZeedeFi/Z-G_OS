//! Lecture de l'identifiant de distribution dans `/etc/os-release`.

use crate::state::Distro;

/// Valeur de `ID=` (sans guillemets, en minuscules). `None` si absente.
pub fn parse_id(content: &str) -> Option<String> {
    content.lines().map(str::trim).find_map(|line| {
        if line.starts_with('#') {
            return None;
        }
        line.strip_prefix("ID=").map(|v| {
            v.trim_matches(|c| c == '"' || c == '\'')
                .to_ascii_lowercase()
        })
    })
}

/// Accepte uniquement un identifiant court et sûr, pour l'afficher et le journaliser.
pub fn sanitize_id(id: &str) -> Option<String> {
    let ok = !id.is_empty()
        && id.len() <= 32
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
        });
    ok.then(|| id.to_owned())
}

/// Distributions supportées. `ID_LIKE` n'est pas utilisé : une distribution dérivée est refusée par défaut.
pub fn distro_from_id(id: &str) -> Option<Distro> {
    match id {
        "debian" => Some(Distro::Debian),
        "ubuntu" => Some(Distro::Ubuntu),
        "arch" => Some(Distro::Arch),
        "fedora" => Some(Distro::Fedora),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_l_identifiant() {
        assert_eq!(
            parse_id("NAME=\"Debian\"\nID=debian\n").as_deref(),
            Some("debian")
        );
        assert_eq!(parse_id("ID=\"arch\"\n").as_deref(), Some("arch"));
        assert_eq!(
            parse_id("# ID=faux\nID='Fedora'\n").as_deref(),
            Some("fedora")
        );
        assert_eq!(parse_id("NAME=x\n"), None);
    }

    #[test]
    fn distributions() {
        assert_eq!(distro_from_id("ubuntu"), Some(Distro::Ubuntu));
        assert_eq!(distro_from_id("linuxmint"), None);
        assert_eq!(distro_from_id("manjaro"), None);
    }

    #[test]
    fn identifiant_assaini() {
        assert_eq!(sanitize_id("debian").as_deref(), Some("debian"));
        assert_eq!(sanitize_id("a b"), None);
        assert_eq!(sanitize_id("../etc"), None);
        assert_eq!(sanitize_id(&"a".repeat(33)), None);
        assert_eq!(sanitize_id(""), None);
    }
}
