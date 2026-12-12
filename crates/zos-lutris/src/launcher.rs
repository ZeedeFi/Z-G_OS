//! Construction de la commande de lancement Lutris.
//!
//! Seule forme utilisée : `lutris:rungameid/<id>`. Elle retrouve le jeu par `games.id` et le lance
//! sans ouvrir l'installeur. La forme `lutris:<slug>` est interdite : elle affiche une boîte de
//! dialogue ou lance une installation.
//!
//! Aucun shell, aucune concaténation de chaîne issue de l'utilisateur : l'identifiant est un entier
//! strictement positif, validé avant construction.

use std::path::Path;

use crate::env::Environment;

/// Variables transmises au processus Lutris. Toute autre variable de l'appelant est retirée
/// (protection contre `LD_PRELOAD` et équivalents).
pub const ENV_ALLOWLIST: &[&str] = &[
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "DBUS_SESSION_BUS_ADDRESS",
    "XDG_RUNTIME_DIR",
    "XDG_DATA_HOME",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
];

/// PATH fixé pour l'enfant, comme pour les commandes de requête de paquets.
pub const CHILD_PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

/// Lit une référence de jeu Z-G OS vers Lutris : uniquement des chiffres, sans signe ni espace.
///
/// `42` -> `Some(42)`. Refusés : chaîne vide, `-1`, `+1`, `1e3`, `1.0`, ` 42`, `042` (zéro initial),
/// plus de 18 chiffres, `0`.
pub fn parse_game_ref(raw: &str) -> Option<i64> {
    let bytes = raw.as_bytes();
    if bytes.is_empty() || bytes.len() > 18 {
        return None;
    }
    if !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    if bytes[0] == b'0' {
        return None;
    }
    let id: i64 = raw.parse().ok()?;
    (id > 0).then_some(id)
}

/// URI de lancement. Prend un `i64` déjà validé : aucune chaîne arbitraire ne peut entrer.
pub fn run_game_uri(id: i64) -> String {
    format!("lutris:rungameid/{id}")
}

/// Environnement transmis à Lutris : PATH fixe, puis les seules variables autorisées.
pub fn child_environment(get: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    let mut env = vec![("PATH".to_owned(), CHILD_PATH.to_owned())];
    for name in ENV_ALLOWLIST {
        if let Some(value) = get(name) {
            if !value.is_empty() && !value.contains('\0') {
                env.push(((*name).to_owned(), value));
            }
        }
    }
    env
}

/// Vérifie que le binaire de lancement est le chemin validé par la détection : un fichier absolu,
/// régulier et exécutable. Aucune résolution de PATH, aucun lien non contrôlé.
pub fn check_binary(path: &Path, env: &dyn Environment) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!("chemin non absolu : {}", path.display()));
    }
    if !env.is_executable(path) {
        return Err(format!("binaire non exécutable : {}", path.display()));
    }
    let real = env
        .canonicalize(path)
        .map_err(|e| format!("binaire illisible ({e}) : {}", path.display()))?;
    if real != path {
        return Err(format!(
            "le binaire a changé depuis la détection : {} -> {}",
            path.display(),
            real.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_valides() {
        assert_eq!(parse_game_ref("42"), Some(42));
        assert_eq!(parse_game_ref("1"), Some(1));
        assert_eq!(
            parse_game_ref("999999999999999999"),
            Some(999_999_999_999_999_999)
        );
    }

    #[test]
    fn references_invalides() {
        for raw in [
            "",
            "0",
            "042",
            "-1",
            "+1",
            " 42",
            "42 ",
            "1e3",
            "1.0",
            "abc",
            "42/1",
            "../42",
            "42;rm -rf /",
            "9999999999999999999",
        ] {
            assert_eq!(parse_game_ref(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn uri_attendue_et_sans_slug() {
        assert_eq!(run_game_uri(42), "lutris:rungameid/42");
        assert!(!run_game_uri(42).contains(';'));
        assert!(!run_game_uri(42).starts_with("lutris:lutris"));
    }

    #[test]
    fn environnement_limite_aux_variables_autorisees() {
        let env = child_environment(|name| match name {
            "HOME" => Some("/home/u".into()),
            "DISPLAY" => Some(":0".into()),
            "LD_PRELOAD" => Some("/tmp/evil.so".into()),
            "ZOS_SECRET" => Some("x".into()),
            _ => None,
        });
        assert!(env.contains(&("HOME".to_owned(), "/home/u".to_owned())));
        assert!(env.contains(&("DISPLAY".to_owned(), ":0".to_owned())));
        assert_eq!(
            env.iter().filter(|(k, _)| k == "PATH").count(),
            1,
            "un seul PATH"
        );
        assert_eq!(env.iter().find(|(k, _)| k == "PATH").unwrap().1, CHILD_PATH);
        assert!(!env.iter().any(|(k, _)| k == "LD_PRELOAD"));
        assert!(!env.iter().any(|(k, _)| k == "ZOS_SECRET"));
    }

    #[test]
    fn valeur_vide_ou_nulle_ignorée() {
        let env = child_environment(|name| match name {
            "HOME" => Some(String::new()),
            "LANG" => Some("a\0b".into()),
            _ => None,
        });
        assert_eq!(env.len(), 1, "PATH seulement");
    }
}
