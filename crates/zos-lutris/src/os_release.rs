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

/// Valeur de `ID_LIKE=` en identifiants assainis, dans l'ordre du fichier. Vide si absente.
pub fn parse_id_like(content: &str) -> Vec<String> {
    content
        .lines()
        .map(str::trim)
        .find_map(|line| {
            if line.starts_with('#') {
                return None;
            }
            line.strip_prefix("ID_LIKE=").map(|v| {
                v.trim_matches(|c| c == '"' || c == '\'')
                    .split_whitespace()
                    .map(str::to_ascii_lowercase)
                    .filter_map(|id| sanitize_id(&id))
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default()
}

/// Distribution reconnue par son identifiant exact.
pub fn distro_from_id(id: &str) -> Option<Distro> {
    match id {
        "debian" => Some(Distro::Debian),
        "ubuntu" => Some(Distro::Ubuntu),
        "arch" => Some(Distro::Arch),
        "fedora" => Some(Distro::Fedora),
        _ => None,
    }
}

/// Distribution supportée pour un identifiant et sa famille `ID_LIKE`.
///
/// L'identifiant exact passe en premier. Sinon, une distribution dérivée n'est acceptée que si sa
/// famille est `debian` ou `ubuntu` : elle utilise `dpkg`, le paquet officiel `lutris` et les mêmes
/// versions amont. Les dérivés d'Arch ou de Fedora restent refusés : leur paquet officiel n'a pas
/// été vérifié.
pub fn distro_from_family(id: &str, id_like: &[String]) -> Option<Distro> {
    if let Some(distro) = distro_from_id(id) {
        return Some(distro);
    }
    id_like.iter().find_map(|family| match family.as_str() {
        "debian" => Some(Distro::Debian),
        "ubuntu" => Some(Distro::Ubuntu),
        _ => None,
    })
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
    fn famille_id_like() {
        assert_eq!(
            parse_id_like("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"),
            vec!["ubuntu".to_owned(), "debian".to_owned()]
        );
        assert_eq!(parse_id_like("ID=arch\n"), Vec::<String>::new());
        assert_eq!(parse_id_like("# ID_LIKE=faux\n"), Vec::<String>::new());
        // Un jeton hostile est écarté, les autres restent.
        assert_eq!(
            parse_id_like("ID_LIKE=\"../x ubuntu\"\n"),
            vec!["ubuntu".to_owned()]
        );
    }

    #[test]
    fn derives_ubuntu_et_debian_acceptes() {
        let mint = parse_id_like("ID=linuxmint\nID_LIKE=ubuntu\n");
        assert_eq!(distro_from_family("linuxmint", &mint), Some(Distro::Ubuntu));
        assert_eq!(distro_from_family("ubuntu", &mint), Some(Distro::Ubuntu));
        let kali = parse_id_like("ID=kali\nID_LIKE=debian\n");
        assert_eq!(distro_from_family("kali", &kali), Some(Distro::Debian));
        // Dérivé d'Arch : refusé, seul le paquet d'Arch a été vérifié.
        let cachy = parse_id_like("ID=cachyos\nID_LIKE=arch\n");
        assert_eq!(distro_from_family("cachyos", &cachy), None);
        // Sans famille : refusé.
        assert_eq!(distro_from_family("inconnue", &[]), None);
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
