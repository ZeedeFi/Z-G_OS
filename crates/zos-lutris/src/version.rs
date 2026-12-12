//! Versions de Lutris : extraction de la version amont et liste des versions validées.

/// Versions amont dont le comportement a été vérifié en lisant leur code : Debian 0.5.14 et
/// Arch/Fedora 0.5.23. Toute autre version produit `UnvalidatedVersion`.
pub const VALIDATED_UPSTREAM_VERSIONS: &[&str] = &["0.5.14", "0.5.23"];

/// Version amont d'une version de paquet de type Debian ou pacman : `[epoch:]amont-révision`.
pub fn upstream_from_debian_like(full: &str) -> Option<String> {
    let without_epoch = full.split_once(':').map_or(full, |(_, rest)| rest);
    let upstream = without_epoch
        .rsplit_once('-')
        .map_or(without_epoch, |(upstream, _)| upstream);
    if upstream.is_empty() {
        None
    } else {
        Some(upstream.to_owned())
    }
}

/// Vrai pour une version amont purement numérique à 2 à 4 composantes (ex. `0.5.14`).
pub fn is_well_formed_upstream(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    (2..=4).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit()))
}

pub fn is_validated(upstream: &str) -> bool {
    is_well_formed_upstream(upstream) && VALIDATED_UPSTREAM_VERSIONS.contains(&upstream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extraction_debian_et_pacman() {
        assert_eq!(
            upstream_from_debian_like("0.5.14-2").as_deref(),
            Some("0.5.14")
        );
        assert_eq!(
            upstream_from_debian_like("1:0.5.14-2").as_deref(),
            Some("0.5.14")
        );
        assert_eq!(
            upstream_from_debian_like("0.5.23-2").as_deref(),
            Some("0.5.23")
        );
        assert_eq!(upstream_from_debian_like("-2"), None);
    }

    #[test]
    fn formes_de_version() {
        assert!(is_well_formed_upstream("0.5.14"));
        assert!(!is_well_formed_upstream("abc"));
        assert!(!is_well_formed_upstream("0..5"));
        assert!(!is_well_formed_upstream("0.5.14.1.2"));
        assert!(!is_well_formed_upstream("0.5.14-rc1"));
    }

    #[test]
    fn versions_validees() {
        assert!(is_validated("0.5.14"));
        assert!(is_validated("0.5.23"));
        assert!(!is_validated("0.5.22"));
        assert!(!is_validated("0.5.14x"));
        assert!(!is_validated("0.5"));
    }
}
