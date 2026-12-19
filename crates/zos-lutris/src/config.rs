//! Fichiers YAML de jeu de Lutris : lecture des sections et modification d'une seule clé.
//!
//! Lutris n'a aucune API d'écriture : la seule voie est le fichier
//! `<CONFIG_DIR>/games/<configpath>.yml`. Un fichier de jeu contient au plus trois sections :
//! `game:`, `system:` et `<runner>:` (par exemple `wine:`).
//!
//! Règles appliquées ici, tirées de l'audit (`docs/AUDIT_LUTRIS_0.5.23.md`) :
//!
//! - jamais de réécriture depuis un modèle : seules les lignes de la clé visée changent ;
//! - les clés inconnues, les commentaires, l'ordre et les valeurs imbriquées sont conservés ;
//! - l'écriture passe par `<fichier>.tmp`, relecture, puis `rename` : un échec ne remplace rien ;
//! - aucune écriture si une instance Lutris tourne : elle écraserait la modification ;
//! - toute valeur est écrite sous forme de scalaire YAML sûr, entre guillemets si nécessaire.
//!
//! Ce module ne lance jamais Lutris et ne touche pas `pga.db`. Le catalogue des clés de chaque
//! onglet reste à relever sur une installation réelle ; nous acceptons donc les clés bien formées.

use std::io;
use std::path::{Path, PathBuf};

use crate::discovery::LutrisPaths;
use crate::env::Environment;
use crate::procs::ProcTable;

/// Sous-dossier des fichiers de jeu, dans `CONFIG_DIR`.
pub const GAMES_DIR: &str = "games";
/// Extension des fichiers de jeu.
pub const CONFIG_SUFFIX: &str = ".yml";
/// Sections toujours acceptées. Tout autre nom doit être celui du runner du jeu.
pub const FIXED_SECTIONS: &[&str] = &["game", "system"];

/// Longueur maximale d'un nom de clé ou de section.
const NAME_MAX: usize = 64;
/// Longueur maximale d'un `configpath` (nom de fichier sans extension).
const CONFIGPATH_MAX: usize = 128;
/// Longueur maximale d'une valeur scalaire.
const VALUE_MAX: usize = 4096;

/// Pourquoi une lecture ou une écriture a été refusée. Aucun cas n'est corrigé automatiquement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// Fichier de jeu absent.
    Missing,
    /// Fichier présent mais illisible.
    Unreadable(String),
    /// `configpath` inutilisable : chemin, `..`, caractère interdit.
    InvalidPath(String),
    /// Section absente ou nom refusé.
    SectionInvalid(String),
    /// Clé absente ou nom refusé.
    KeyInvalid(String),
    /// Valeur refusée : trop longue ou caractère de contrôle.
    ValueInvalid(String),
    /// Écriture, relecture ou renommage en échec.
    WriteFailed(String),
    /// Le fichier temporaire ne relit pas ce qui vient d'être écrit.
    ExistingChanged,
    /// Une instance Lutris tourne : l'écriture serait écrasée par sa prochaine sauvegarde.
    LutrisRunning(u32),
}

impl ConfigError {
    /// Nom stable, exposé au protocole.
    pub fn code(&self) -> &'static str {
        match self {
            ConfigError::Missing => "ConfigMissing",
            ConfigError::Unreadable(_) => "ConfigUnreadable",
            ConfigError::InvalidPath(_) => "ConfigPathInvalid",
            ConfigError::SectionInvalid(_) => "ConfigSectionInvalid",
            ConfigError::KeyInvalid(_) => "ConfigKeyInvalid",
            ConfigError::ValueInvalid(_) => "ConfigValueInvalid",
            ConfigError::WriteFailed(_) => "ConfigWriteFailed",
            ConfigError::ExistingChanged => "ConfigChanged",
            ConfigError::LutrisRunning(_) => "LutrisRunning",
        }
    }
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::Missing => write!(f, "fichier de configuration Lutris absent"),
            ConfigError::Unreadable(m) => write!(f, "fichier de configuration illisible : {m}"),
            ConfigError::InvalidPath(m) => write!(f, "chemin de configuration refusé : {m}"),
            ConfigError::SectionInvalid(m) => write!(f, "section refusée : {m}"),
            ConfigError::KeyInvalid(m) => write!(f, "clé refusée : {m}"),
            ConfigError::ValueInvalid(m) => write!(f, "valeur refusée : {m}"),
            ConfigError::WriteFailed(m) => write!(f, "écriture refusée : {m}"),
            ConfigError::ExistingChanged => {
                write!(f, "le fichier temporaire ne relit pas le contenu écrit")
            }
            ConfigError::LutrisRunning(pid) => write!(
                f,
                "une instance Lutris tourne (pid {pid}) : écriture refusée"
            ),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Section, clé et paires d'une table imbriquée (`system: env:`, `<runner>: overrides:`).
pub type NestedTable = (String, String, Vec<(String, String)>);

/// Un fichier de jeu lu : sections, clés scalaires et tables imbriquées, dans l'ordre du fichier.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameConfig {
    sections: Vec<(String, Vec<(String, String)>)>,
    nested: Vec<NestedTable>,
}

impl GameConfig {
    /// Lit les sections, les scalaires de premier niveau et les tables de niveau deux
    /// (`system: env:`, `<runner>: overrides:`). Les listes et les niveaux plus profonds sont
    /// ignorés à la lecture et **conservés** à l'écriture.
    pub fn parse(text: &str) -> Self {
        let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
        let mut nested: Vec<NestedTable> = Vec::new();
        let mut base: Option<usize> = None;
        // Dernière clé de niveau un dont la valeur est vide : c'est un en-tête de table.
        let mut table_header: Option<(usize, String, usize)> = None;
        for line in text.lines() {
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            let indent = indent_of(line);
            if indent == 0 {
                if let Some(name) = section_header(line) {
                    sections.push((name.to_owned(), Vec::new()));
                    base = None;
                    table_header = None;
                }
                continue;
            }
            let Some(section_index) = sections.len().checked_sub(1) else {
                continue;
            };
            let level = *base.get_or_insert(indent);
            if indent > level {
                if let Some((index, key, header_indent)) = &table_header {
                    if *index == section_index && *header_indent == level {
                        if let Some((subkey, value)) = scalar_entry(line.trim_start()) {
                            if !subkey.is_empty() {
                                let section = sections[section_index].0.clone();
                                let entry = nested
                                    .iter_mut()
                                    .find(|(s, k, _)| s == &section && k == key);
                                let values = match entry {
                                    Some(entry) => &mut entry.2,
                                    None => {
                                        nested.push((section, key.clone(), Vec::new()));
                                        &mut nested.last_mut().unwrap().2
                                    }
                                };
                                values.push((subkey.to_owned(), decode_scalar(value)));
                            }
                        }
                    }
                }
                continue;
            }
            table_header = None;
            if indent != level {
                continue;
            }
            if let Some((key, value)) = scalar_entry(line.trim_start()) {
                let key = key.to_owned();
                let value = decode_scalar(value);
                if value.is_empty() {
                    table_header = Some((section_index, key.clone(), level));
                }
                sections[section_index].1.push((key, value));
            }
        }
        Self { sections, nested }
    }

    /// Noms des sections présentes, dans l'ordre du fichier.
    pub fn sections(&self) -> Vec<&str> {
        self.sections.iter().map(|(n, _)| n.as_str()).collect()
    }

    /// Contenu d'une section : clés scalaires dans l'ordre du fichier.
    pub fn section(&self, name: &str) -> Option<&[(String, String)]> {
        self.sections
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, keys)| keys.as_slice())
    }

    /// Valeur d'une clé, si elle est présente et scalaire.
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.section(section)?
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Toutes les tables imbriquées présentes, dans l'ordre du fichier.
    pub fn mappings(&self) -> &[NestedTable] {
        &self.nested
    }

    /// Contenu d'une table imbriquée, dans l'ordre du fichier. Aucune clé absente n'est inventée.
    pub fn mapping(&self, section: &str, key: &str) -> &[(String, String)] {
        self.nested
            .iter()
            .find(|(s, k, _)| s == section && k == key)
            .map(|(_, _, values)| values.as_slice())
            .unwrap_or_default()
    }

    /// Vrai si une section existe.
    pub fn has_section(&self, name: &str) -> bool {
        self.sections.iter().any(|(n, _)| n == name)
    }
}

/// Chemin du fichier de jeu `<CONFIG_DIR>/games/<configpath>.yml`.
///
/// Le `configpath` vient de `pga.db` : il est validé comme nom de fichier, jamais comme chemin.
pub fn config_path(paths: &LutrisPaths, configpath: &str) -> Result<PathBuf, ConfigError> {
    if configpath.is_empty() || configpath.len() > CONFIGPATH_MAX {
        return Err(ConfigError::InvalidPath("longueur".into()));
    }
    let safe = configpath
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.');
    if !safe || configpath == "." || configpath == ".." || configpath.contains("..") {
        return Err(ConfigError::InvalidPath(configpath.to_owned()));
    }
    Ok(paths
        .config_dir
        .join(GAMES_DIR)
        .join(format!("{configpath}{CONFIG_SUFFIX}")))
}

/// Lit un fichier de jeu. Un fichier absent n'est pas créé.
pub fn read(env: &dyn Environment, path: &Path) -> Result<GameConfig, ConfigError> {
    let text = env.read_file(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => ConfigError::Missing,
        _ => ConfigError::Unreadable(e.to_string()),
    })?;
    Ok(GameConfig::parse(&text))
}

/// Modifie **une seule** clé d'une section et écrit le fichier de façon atomique.
///
/// `value = None` supprime la clé. Une section absente est créée si la valeur est donnée.
/// Renvoie le fichier relu après écriture.
pub fn set_key(
    env: &dyn Environment,
    path: &Path,
    section: &str,
    key: &str,
    value: Option<&str>,
) -> Result<GameConfig, ConfigError> {
    let text = env.read_file(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => ConfigError::Missing,
        _ => ConfigError::Unreadable(e.to_string()),
    })?;
    let updated = apply_key(&text, section, key, value)?;
    let tmp = tmp_path(path);
    env.write_file(&tmp, &updated)
        .map_err(|e| ConfigError::WriteFailed(e.to_string()))?;
    let check = env
        .read_file(&tmp)
        .map_err(|e| ConfigError::WriteFailed(e.to_string()))?;
    if check != updated {
        return Err(ConfigError::ExistingChanged);
    }
    env.rename(&tmp, path)
        .map_err(|e| ConfigError::WriteFailed(e.to_string()))?;
    Ok(GameConfig::parse(&updated))
}

/// Refuse toute écriture si une instance Lutris du même uid tourne.
///
/// Lutris garde ses fichiers en mémoire et les réécrit : une modification faite pendant qu'il
/// tourne serait perdue, ou pire, mélangée.
pub fn refuse_if_lutris_runs(table: &ProcTable, binary: &Path, me: u32) -> Result<(), ConfigError> {
    let uid = table.uid_of(me).ok_or_else(|| {
        ConfigError::WriteFailed("propriétaire du processus courant inconnu".into())
    })?;
    let mut running = table.instances(binary, uid, &[me]);
    running.sort_unstable();
    match running.first() {
        Some(pid) => Err(ConfigError::LutrisRunning(*pid)),
        None => Ok(()),
    }
}

/// Applique la modification au texte, sans disque. Utilisé par `set_key` et par les tests.
pub fn apply_key(
    text: &str,
    section: &str,
    key: &str,
    value: Option<&str>,
) -> Result<String, ConfigError> {
    validate_section(section)?;
    validate_key(key)?;
    if let Some(v) = value {
        validate_value(v)?;
    }
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    match section_header_index(&lines, section) {
        Some(start) => {
            let end = section_end(&lines, start);
            let base = section_base_indent(&lines, start, end);
            let existing = (start + 1..end).find(|&i| {
                indent_of(&lines[i]) == base && top_level_key(lines[i].trim_start()) == Some(key)
            });
            let line = match value {
                Some(v) => format!("{}{key}: {}", " ".repeat(base), format_scalar(v)),
                None => String::new(),
            };
            match (existing, value) {
                (Some(i), Some(_)) => lines[i] = line,
                (Some(i), None) => {
                    lines.remove(i);
                }
                (None, Some(_)) => {
                    // Insertion après la dernière ligne non vide de la section : le fichier garde
                    // son ordre, ses commentaires et ses valeurs imbriquées.
                    let mut at = end;
                    while at > start + 1 && lines[at - 1].trim().is_empty() {
                        at -= 1;
                    }
                    lines.insert(at, line);
                }
                (None, None) => {}
            }
        }
        None => {
            let Some(v) = value else {
                return Ok(text.to_owned());
            };
            while lines.last().is_some_and(|l| l.is_empty()) {
                lines.pop();
            }
            lines.push(format!("{section}:"));
            lines.push(format!("  {key}: {}", format_scalar(v)));
            lines.push(String::new());
        }
    }
    Ok(lines.join("\n"))
}

/// Scalaire YAML sûr : nu si le texte ne peut pas être confondu avec autre chose, sinon entre
/// guillemets. Aucune séquence d'échappement exotique n'est produite.
pub fn format_scalar(value: &str) -> String {
    // YAML n'interdit un caractère en tête que s'il forme ensuite la syntaxe ; `--windowed` et
    // `-x` restent donc nus, `- item` non.
    let leading = matches!(
        value.as_bytes().first(),
        Some(b'!')
            | Some(b'&')
            | Some(b'*')
            | Some(b'[')
            | Some(b']')
            | Some(b'{')
            | Some(b'}')
            | Some(b'#')
            | Some(b'|')
            | Some(b'>')
            | Some(b'@')
            | Some(b'%')
            | Some(b'`')
            | Some(b'\'')
            | Some(b'"')
            | Some(b' ')
            | Some(b',')
    ) || value == "-"
        || value.starts_with("- ")
        || value.starts_with("? ")
        || value.starts_with(": ");
    let plain = !value.is_empty()
        && !leading
        && !value.chars().any(|c| c.is_control())
        && !value.ends_with(' ')
        && !value.contains(": ")
        && !value.contains(" #")
        && !value.ends_with(':')
        && !matches!(
            value.to_ascii_lowercase().as_str(),
            "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "~" | "none"
        )
        && value.parse::<f64>().is_err();
    if plain {
        value.to_owned()
    } else {
        let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    }
}

/// Décode un scalaire écrit par Lutris ou par nous : guillemets doubles, guillemets simples, ou
/// texte nu. Aucune autre forme YAML (liste, dictionnaire, ancre) n'est interprétée.
pub fn decode_scalar(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        let inner = &raw[1..raw.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        }
        out
    } else if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        raw[1..raw.len() - 1].replace("''", "'")
    } else {
        raw.to_owned()
    }
}

fn validate_section(section: &str) -> Result<(), ConfigError> {
    if FIXED_SECTIONS.contains(&section) {
        return Ok(());
    }
    let ok = !section.is_empty()
        && section.len() <= NAME_MAX
        && section
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(ConfigError::SectionInvalid(section.to_owned()))
    }
}

fn validate_key(key: &str) -> Result<(), ConfigError> {
    let ok = !key.is_empty()
        && key.len() <= NAME_MAX
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if ok {
        Ok(())
    } else {
        Err(ConfigError::KeyInvalid(key.to_owned()))
    }
}

fn validate_value(value: &str) -> Result<(), ConfigError> {
    if value.len() > VALUE_MAX {
        return Err(ConfigError::ValueInvalid("valeur trop longue".into()));
    }
    if value.chars().any(|c| c.is_control() && c != '\t') {
        return Err(ConfigError::ValueInvalid("caractère de contrôle".into()));
    }
    Ok(())
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    name.push_str(".tmp");
    path.with_file_name(name)
}

/// `section:` en début de ligne, sans indentation.
fn section_header(line: &str) -> Option<&str> {
    if line.starts_with(' ') || line.starts_with('\t') {
        return None;
    }
    let name = line.trim_end().strip_suffix(':')?;
    if name.is_empty() || name.contains(':') || name.starts_with('#') {
        return None;
    }
    Some(name)
}

fn section_header_index(lines: &[String], section: &str) -> Option<usize> {
    lines
        .iter()
        .position(|l| section_header(l) == Some(section))
}

/// Indentation d'une ligne : espaces et tabulations de tête.
fn indent_of(line: &str) -> usize {
    line.bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .count()
}

/// Niveau d'indentation des clés de la section : celui de sa première ligne indentée, 2 sinon.
fn section_base_indent(lines: &[String], start: usize, end: usize) -> usize {
    for line in &lines[start + 1..end] {
        if line.trim().is_empty() {
            continue;
        }
        let indent = indent_of(line);
        if indent > 0 {
            return indent;
        }
    }
    2
}

/// Fin de la section : prochaine ligne de premier niveau qui n'est ni une clé ni un commentaire.
fn section_end(lines: &[String], start: usize) -> usize {
    for (i, line) in lines.iter().enumerate().skip(start + 1) {
        if line.trim().is_empty() || indent_of(line) > 0 {
            continue;
        }
        if line.trim_start().starts_with('#') {
            continue;
        }
        if section_header(line).is_some() {
            return i;
        }
    }
    lines.len()
}

/// Clé scalaire de premier niveau d'une section : `clé: valeur`.
fn scalar_entry(line: &str) -> Option<(&str, &str)> {
    if line.starts_with('-') {
        return None;
    }
    let (key, value) = line.split_once(':')?;
    let key = key.trim();
    if key.is_empty() || key.contains(' ') {
        return None;
    }
    Some((key, value.trim()))
}

fn top_level_key(line: &str) -> Option<&str> {
    scalar_entry(line).map(|(k, _)| k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeEnv;

    const YAML: &str = "game:\n  exe: /games/celeste.exe\n  args: \"--fullscreen\"\n  # commentaire conservé\nsystem:\n  env:\n    DXVK_HUD: fps\nwine:\n  version: staging-9.0\n";

    fn env_with(path: &str, content: &str) -> FakeEnv {
        FakeEnv::default()
            .with_var("HOME", "/home/u")
            .with_dir("/home/u/.config/lutris")
            .with_file(path, content)
    }

    #[test]
    fn lecture_des_sections_et_des_scalaires() {
        let cfg = GameConfig::parse(YAML);
        assert_eq!(cfg.sections(), vec!["game", "system", "wine"]);
        assert_eq!(cfg.get("game", "exe"), Some("/games/celeste.exe"));
        assert_eq!(cfg.get("game", "args"), Some("--fullscreen"));
        assert_eq!(cfg.get("wine", "version"), Some("staging-9.0"));
        assert_eq!(cfg.get("game", "absent"), None);
        assert!(cfg.has_section("system"));
        assert!(!cfg.has_section("dolphin"));
        // Valeur imbriquée : clé vide exposée, contenu imbriqué conservé à l'écriture.
        assert_eq!(cfg.get("system", "env"), Some(""));
    }

    #[test]
    fn modification_d_une_cle_conserve_tout_le_reste() {
        let out = apply_key(YAML, "game", "args", Some("--windowed")).unwrap();
        assert!(out.contains("  args: --windowed"));
        assert!(out.contains("  exe: /games/celeste.exe"));
        assert!(out.contains("  # commentaire conservé"));
        assert!(out.contains("    DXVK_HUD: fps"));
        assert!(out.contains("wine:\n  version: staging-9.0"));
        // Une seule ligne change.
        let before: Vec<&str> = YAML.lines().collect();
        let after: Vec<&str> = out.lines().collect();
        assert_eq!(before.len(), after.len());
        assert_eq!(
            before
                .iter()
                .zip(after.iter())
                .filter(|(a, b)| a != b)
                .count(),
            1
        );
    }

    #[test]
    fn ajout_d_une_cle_et_d_une_section() {
        let out = apply_key(YAML, "game", "working_dir", Some("/games")).unwrap();
        assert!(out.contains("  working_dir: /games"));
        assert!(out.find("working_dir").unwrap() > out.find("args").unwrap());

        let out = apply_key(YAML, "dolphin", "backend", Some("dolphin")).unwrap();
        assert!(out.ends_with("dolphin:\n  backend: dolphin\n"));
        assert!(out.contains("wine:\n  version: staging-9.0"));
    }

    #[test]
    fn suppression_d_une_cle() {
        let out = apply_key(YAML, "game", "args", None).unwrap();
        assert!(!out.contains("args"));
        assert!(out.contains("exe: /games/celeste.exe"));
        // Clé ou section absente : rien ne change, aucune erreur.
        assert_eq!(apply_key(YAML, "game", "absent", None).unwrap(), YAML);
        assert_eq!(apply_key(YAML, "system", "absent", None).unwrap(), YAML);
    }

    #[test]
    fn noms_refuses() {
        for bad in ["../x", "a/b", "", "Game", "a b"] {
            assert!(
                matches!(
                    apply_key(YAML, bad, "exe", Some("x")),
                    Err(ConfigError::SectionInvalid(_))
                ),
                "section {bad:?}"
            );
            assert!(
                matches!(
                    apply_key(YAML, "game", bad, Some("x")),
                    Err(ConfigError::KeyInvalid(_))
                ),
                "clé {bad:?}"
            );
        }
        assert!(matches!(
            apply_key(YAML, "game", "exe", Some("a\nb")),
            Err(ConfigError::ValueInvalid(_))
        ));
    }

    #[test]
    fn valeurs_dangereuses_entre_guillemets() {
        assert_eq!(format_scalar("0.5.14"), "0.5.14");
        assert_eq!(format_scalar("/games/celeste.exe"), "/games/celeste.exe");
        assert_eq!(format_scalar("true"), "\"true\"");
        assert_eq!(format_scalar(""), "\"\"");
        assert_eq!(format_scalar("-x"), "-x");
        assert_eq!(format_scalar("- x"), "\"- x\"");
        assert_eq!(format_scalar("a: b"), "\"a: b\"");
        assert_eq!(format_scalar("a #b"), "\"a #b\"");
        // Un guillemet au milieu ne demande pas de citation.
        assert_eq!(format_scalar("a\"b"), "a\"b");
        assert_eq!(decode_scalar("\"a\\\"b\""), "a\"b");
        assert_eq!(decode_scalar("'a''b'"), "a'b");
        assert_eq!(decode_scalar("--windowed"), "--windowed");
        // La valeur écrite reste relisible comme chaîne.
        let out = apply_key("game:\n", "game", "year", Some("1998")).unwrap();
        assert_eq!(out, "game:\n  year: \"1998\"\n");
    }

    #[test]
    fn tables_imbriquees_lues_sans_modifier_le_fichier() {
        let cfg = GameConfig::parse(YAML);
        assert_eq!(cfg.get("game", "exe"), Some("/games/celeste.exe"));
        assert_eq!(
            cfg.mapping("system", "env"),
            &[("DXVK_HUD".to_owned(), "fps".to_owned())]
        );
        assert!(cfg.mapping("system", "absente").is_empty());
        assert!(cfg.mapping("wine", "env").is_empty());
    }

    #[test]
    fn chemin_de_fichier_valide() {
        let paths = LutrisPaths {
            config_dir: PathBuf::from("/home/u/.config/lutris"),
            data_dir: PathBuf::from("/home/u/.local/share/lutris"),
            db_path: PathBuf::from("/home/u/.local/share/lutris/pga.db"),
            data_home: PathBuf::from("/home/u/.local/share"),
        };
        assert_eq!(
            config_path(&paths, "celeste-1700000000").unwrap(),
            PathBuf::from("/home/u/.config/lutris/games/celeste-1700000000.yml")
        );
        for bad in ["", "..", "a/b", "../x", "a\\b"] {
            assert!(
                matches!(config_path(&paths, bad), Err(ConfigError::InvalidPath(_))),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn ecriture_atomique_par_fichier_temporaire() {
        let path = "/home/u/.config/lutris/games/celeste-1.yml";
        let env = env_with(path, YAML);
        let after = set_key(&env, Path::new(path), "game", "args", Some("--windowed")).unwrap();
        assert_eq!(after.get("game", "args"), Some("--windowed"));
        // Le temporaire est bien passé par un renommage : il n'existe plus comme fichier distinct.
        assert!(env.visible(Path::new(&format!("{path}.tmp"))).is_none());
        assert!(env.visible(Path::new(path)).unwrap().contains("--windowed"));
    }

    #[test]
    fn fichier_absent_jamais_cree() {
        let env = FakeEnv::default();
        let path = Path::new("/home/u/.config/lutris/games/absent-1.yml");
        assert_eq!(read(&env, path), Err(ConfigError::Missing));
        assert_eq!(
            set_key(&env, path, "game", "exe", Some("/x")).unwrap_err(),
            ConfigError::Missing
        );
        assert!(env.visible(path).is_none());
    }

    #[test]
    fn instance_lutris_refusee() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let table = ProcTable::system();
        let me = std::process::id();
        let uid = table.uid_of(me).expect("uid lisible");
        // Nous-mêmes : exclu, donc aucune instance.
        let our_exe = std::fs::read_link("/proc/self/exe").expect("lien de notre exécutable");
        assert!(refuse_if_lutris_runs(&table, &our_exe, me).is_ok());

        let mut dir = std::env::temp_dir();
        dir.push(format!("zos-config-instance-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("lutris");
        fs::write(&exe, b"#!/bin/sh\nsleep 30\n").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        let mut child = std::process::Command::new(&exe)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut found = None;
        while std::time::Instant::now() < deadline {
            match refuse_if_lutris_runs(&table, &exe, me) {
                Ok(()) => std::thread::sleep(std::time::Duration::from_millis(10)),
                Err(e) => {
                    found = Some(e);
                    break;
                }
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_dir_all(&dir);
        assert!(
            matches!(found, Some(ConfigError::LutrisRunning(_))),
            "instance non détectée : {found:?}, uid {uid}"
        );
    }
}
