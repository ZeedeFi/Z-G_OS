//! Découverte des jeux Lutris : lecture de `pga.db` en lecture seule.
//!
//! Garanties :
//! - la base est ouverte avec `SQLITE_OPEN_READ_ONLY` : aucune écriture n'est possible ;
//! - Lutris n'est jamais exécuté, aucun fichier YAML n'est lu, aucun processus n'est lancé ;
//! - le schéma est vérifié avant toute lecture ; une colonne requise absente donne `SchemaUnknown` ;
//! - une base absente, verrouillée ou illisible donne un état explicite, jamais une réparation.
//!
//! L'identité d'un jeu est la colonne `id` de la table `games`. Le `slug` n'est pas unique : il sert
//! seulement à l'affichage. Un jeu est considéré installé si `installed = 1` ET `configpath` non vide,
//! ce qui reproduit la règle de Lutris (`Game.is_installed`).

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::ffi::ErrorCode;
use rusqlite::{Connection, OpenFlags, OptionalExtension};

use crate::env::Environment;

pub const DB_FILE_NAME: &str = "pga.db";
pub const CONF_FILE_NAME: &str = "lutris.conf";

/// Délai d'attente maximal quand Lutris tient la base. Au-delà : `Locked`.
pub const DB_BUSY_TIMEOUT: Duration = Duration::from_millis(1500);

/// Colonnes sans lesquelles la lecture est refusée.
pub const REQUIRED_COLUMNS: &[&str] = &["id", "name", "installed", "configpath"];

/// Les 23 colonnes de `games` dans Lutris 0.5.23 (`database/schema.py`). Aucune valeur n'est
/// inventée : une colonne absente de la base reste `None` dans le modèle.
pub const KNOWN_COLUMNS: &[&str] = &[
    "id",
    "name",
    "sortname",
    "slug",
    "installer_slug",
    "parent_slug",
    "platform",
    "runner",
    "executable",
    "directory",
    "updated",
    "lastplayed",
    "installed",
    "installed_at",
    "year",
    "configpath",
    "has_custom_banner",
    "has_custom_icon",
    "has_custom_coverart_big",
    "playtime",
    "service",
    "service_id",
    "discord_id",
];

/// Catégorie Lutris. `.hidden` et `favorite` sont des catégories réservées, pas des colonnes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameCategory {
    pub id: i64,
    pub name: String,
    pub game_ids: Vec<i64>,
}

impl GameCategory {
    /// Catégorie masquante de Lutris (`Game.is_hidden`).
    pub const HIDDEN: &'static str = ".hidden";
    /// Catégorie des favoris de Lutris (`Game.is_favorite`).
    pub const FAVORITE: &'static str = "favorite";
}

/// Emplacements Lutris résolus pour l'utilisateur courant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LutrisPaths {
    /// `CONFIG_DIR` : contient `lutris.conf` et le dossier `games/`.
    pub config_dir: PathBuf,
    /// `DATA_DIR` : contient `pga.db`, `coverart/` et `banners/`.
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    /// Racine XDG des données, utilisée par Lutris pour les icônes du bureau.
    pub data_home: PathBuf,
}

impl LutrisPaths {
    /// Dossier des fichiers de jeu (`<CONFIG_DIR>/games`).
    pub fn games_dir(&self) -> PathBuf {
        self.config_dir.join("games")
    }

    /// Dossier des illustrations téléchargées ou posées par l'utilisateur (`<DATA_DIR>/coverart`).
    pub fn coverart_dir(&self) -> PathBuf {
        self.data_dir.join("coverart")
    }

    /// Dossier des bannières (`<DATA_DIR>/banners`).
    pub fn banners_dir(&self) -> PathBuf {
        self.data_dir.join("banners")
    }

    /// Dossier des icônes hicolor de l'utilisateur (`settings.ICON_PATH` de Lutris 0.5.23).
    pub fn icons_dir(&self) -> PathBuf {
        self.data_home
            .join("icons")
            .join("hicolor")
            .join("128x128")
            .join("apps")
    }
}

impl LutrisPaths {
    /// Résout les chemins comme Lutris 0.5.23 :
    ///
    /// - `CONFIG_DIR` = `$XDG_CONFIG_HOME/lutris` **si ce dossier existe déjà**, sinon
    ///   `$XDG_DATA_HOME/lutris` (repli identique à `paths.py` de Lutris 0.5.23) ;
    /// - `pga.db` = `$XDG_DATA_HOME/lutris/pga.db`, sauf surcharge `pga_path` de
    ///   `<CONFIG_DIR>/lutris.conf`.
    ///
    /// Aucune dotation par défaut n'est inventée : si `HOME` manque, la résolution échoue. Une
    /// surcharge `pga_path` relative est refusée : elle dépendrait du répertoire courant.
    pub fn resolve(env: &dyn Environment) -> Option<Self> {
        let data_home = xdg_dir(env, "XDG_DATA_HOME")
            .or_else(|| home_dir(env).map(|h| h.join(".local/share")))?;
        let config_home =
            xdg_dir(env, "XDG_CONFIG_HOME").or_else(|| home_dir(env).map(|h| h.join(".config")))?;
        let data_dir = data_home.join("lutris");
        let user_config_dir = config_home.join("lutris");
        // Lutris ne prend `~/.config/lutris` que si ce dossier existe déjà ; sinon il bascule sur
        // le dossier de données. Ne pas appliquer ce repli ferait lire `lutris.conf` et écrire les
        // fichiers de jeu au mauvais endroit sur une installation neuve.
        let config_dir = if env.is_dir(&user_config_dir) {
            user_config_dir
        } else {
            data_dir.clone()
        };
        let configured = env
            .read_file(&config_dir.join(CONF_FILE_NAME))
            .ok()
            .and_then(|content| pga_path_from_conf(&content));
        let db_path = match configured {
            Some(p) if p.is_absolute() => p,
            _ => data_dir.join(DB_FILE_NAME),
        };
        Some(Self {
            config_dir,
            data_dir,
            db_path,
            data_home,
        })
    }
}

fn xdg_dir(env: &dyn Environment, var: &str) -> Option<PathBuf> {
    env.var(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn home_dir(env: &dyn Environment) -> Option<PathBuf> {
    env.var("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// Lit `pga_path` dans la section `[lutris]` de `lutris.conf`.
///
/// Le format est celui de `configparser` : délimiteurs `=` et `:`, commentaires `#` et `;`.
/// Aucune variable n'est interprétée et aucune valeur n'est exécutée.
pub fn pga_path_from_conf(content: &str) -> Option<PathBuf> {
    setting_from_conf(content, "pga_path").map(PathBuf::from)
}

/// Lit une clé de la section `[lutris]` de `lutris.conf`. Même grammaire que `configparser` :
/// délimiteurs `=` et `:`, commentaires `#` et `;`, aucune variable interprétée.
pub fn setting_from_conf(content: &str, key: &str) -> Option<String> {
    let mut in_section = false;
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = name.trim() == "lutris";
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((name, value)) = split_setting(line) else {
            continue;
        };
        if name == key {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}

fn split_setting(line: &str) -> Option<(&str, &str)> {
    let eq = line.find('=');
    let colon = line.find(':');
    let at = match (eq, colon) {
        (Some(a), Some(b)) => a.min(b),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    Some((line[..at].trim(), line[at + 1..].trim()))
}

/// Un jeu tel que lu dans `pga.db`. Aucun champ n'est déduit ni réparé.
#[derive(Debug, Clone, PartialEq)]
pub struct LutrisGame {
    /// `games.id` : identité stable pendant la vie de la base.
    pub id: i64,
    pub name: String,
    pub sortname: Option<String>,
    /// Non unique dans Lutris : affichage seulement.
    pub slug: Option<String>,
    pub installer_slug: Option<String>,
    pub parent_slug: Option<String>,
    pub runner: Option<String>,
    pub platform: Option<String>,
    /// Colonne déclarée par Lutris 0.5.23 mais jamais écrite par son code cœur.
    pub executable: Option<String>,
    pub directory: Option<String>,
    pub updated: Option<String>,
    /// `games.lastplayed` : secondes Unix.
    pub lastplayed: Option<i64>,
    /// `installed = 1` ET `configpath` non vide, comme `Game.is_installed` de Lutris.
    pub installed: bool,
    /// `games.installed_at` : secondes Unix.
    pub installed_at: Option<i64>,
    /// Année de sortie, renseignée par les seuls scripts d'installateur qui la déclarent.
    pub year: Option<i64>,
    pub config_path: Option<String>,
    /// Illustrations personnelles posées par l'utilisateur (`has_custom_*`). Lutris ne stocke pas
    /// l'image elle-même dans `pga.db` : seul le drapeau est connu ici.
    pub custom_icon: bool,
    pub custom_banner: bool,
    pub custom_coverart: bool,
    /// `games.playtime` : **heures** (REAL) dans Lutris, jamais converti ici.
    pub playtime_hours: Option<f64>,
    pub service: Option<String>,
    pub service_id: Option<String>,
    pub discord_id: Option<String>,
    /// Catégories réellement associées au jeu (`categories` / `games_categories`).
    pub categories: Vec<String>,
}

impl LutrisGame {
    /// Vrai si la catégorie réservée `.hidden` est associée au jeu.
    pub fn is_hidden(&self) -> bool {
        self.categories.iter().any(|c| c == GameCategory::HIDDEN)
    }

    /// Vrai si la catégorie réservée `favorite` est associée au jeu.
    pub fn is_favorite(&self) -> bool {
        self.categories.iter().any(|c| c == GameCategory::FAVORITE)
    }
}

/// Pourquoi la lecture a échoué. Aucun de ces cas n'est corrigé automatiquement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoveryError {
    /// `pga.db` absent.
    Missing,
    /// Base verrouillée par Lutris pendant le délai d'attente.
    Locked,
    /// Colonnes requises absentes.
    SchemaUnknown(Vec<String>),
    /// Toute autre erreur SQLite ou d'E/S. Le détail est conservé pour le diagnostic.
    QueryFailed(String),
}

impl DiscoveryError {
    pub fn code(&self) -> &'static str {
        match self {
            DiscoveryError::Missing => "DatabaseMissing",
            DiscoveryError::Locked => "DatabaseLocked",
            DiscoveryError::SchemaUnknown(_) => "SchemaUnknown",
            DiscoveryError::QueryFailed(_) => "QueryFailed",
        }
    }
}

/// Lit tous les jeux de `pga.db` en lecture seule, avec le délai d'attente par défaut.
pub fn discover(path: &Path) -> Result<Vec<LutrisGame>, DiscoveryError> {
    discover_with_timeout(path, DB_BUSY_TIMEOUT)
}

/// Variante utilisée par les tests pour ne pas attendre le délai complet.
pub fn discover_with_timeout(
    path: &Path,
    timeout: Duration,
) -> Result<Vec<LutrisGame>, DiscoveryError> {
    if !path.is_file() {
        return Err(DiscoveryError::Missing);
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags).map_err(|e| match e {
        rusqlite::Error::SqliteFailure(f, _)
            if matches!(f.code, ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) =>
        {
            DiscoveryError::Locked
        }
        other => DiscoveryError::QueryFailed(other.to_string()),
    })?;
    conn.busy_timeout(timeout)
        .map_err(|e| DiscoveryError::QueryFailed(e.to_string()))?;

    let present = table_columns(&conn)?;
    let missing: Vec<String> = REQUIRED_COLUMNS
        .iter()
        .filter(|c| !present.iter().any(|p| p == **c))
        .map(|c| (*c).to_owned())
        .collect();
    if !missing.is_empty() {
        return Err(DiscoveryError::SchemaUnknown(missing));
    }

    let wanted: Vec<&str> = KNOWN_COLUMNS
        .iter()
        .copied()
        .filter(|c| present.iter().any(|p| p == c))
        .collect();
    let sql = format!("SELECT {} FROM games ORDER BY id", wanted.join(", "));
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| DiscoveryError::QueryFailed(e.to_string()))?;
    let index = |name: &str| wanted.iter().position(|c| *c == name);
    let categories = read_categories(&conn)?;

    let rows = stmt
        .query_map([], |row| {
            let text = |i: Option<usize>| -> rusqlite::Result<Option<String>> {
                match i {
                    Some(i) => Ok(row
                        .get::<_, Option<String>>(i)?
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())),
                    None => Ok(None),
                }
            };
            let number = |i: Option<usize>| -> rusqlite::Result<Option<i64>> {
                match i {
                    Some(i) => row.get::<_, Option<i64>>(i),
                    None => Ok(None),
                }
            };
            let hours = |i: Option<usize>| -> rusqlite::Result<Option<f64>> {
                match i {
                    Some(i) => row.get::<_, Option<f64>>(i),
                    None => Ok(None),
                }
            };
            let id = match number(index("id"))? {
                Some(id) => id,
                None => {
                    return Err(rusqlite::Error::InvalidColumnType(
                        0,
                        "id".into(),
                        rusqlite::types::Type::Null,
                    ));
                }
            };
            let installed_flag = number(index("installed"))?.unwrap_or(0) != 0;
            let config_path = text(index("configpath"))?;
            let flag = |name: &str| match index(name) {
                Some(i) => row.get::<_, Option<i64>>(i).map(|v| v.unwrap_or(0) != 0),
                None => Ok(false),
            };
            let mut game_categories = Vec::new();
            for category in &categories {
                if category.game_ids.contains(&id) {
                    game_categories.push(category.name.clone());
                }
            }
            Ok(LutrisGame {
                id,
                name: text(index("name"))?.unwrap_or_default(),
                sortname: text(index("sortname"))?,
                slug: text(index("slug"))?,
                installer_slug: text(index("installer_slug"))?,
                parent_slug: text(index("parent_slug"))?,
                runner: text(index("runner"))?,
                platform: text(index("platform"))?,
                executable: text(index("executable"))?,
                directory: text(index("directory"))?,
                updated: text(index("updated"))?,
                lastplayed: number(index("lastplayed"))?,
                installed: installed_flag && config_path.is_some(),
                installed_at: number(index("installed_at"))?,
                year: number(index("year"))?,
                config_path,
                custom_icon: flag("has_custom_icon")?,
                custom_banner: flag("has_custom_banner")?,
                custom_coverart: flag("has_custom_coverart_big")?,
                playtime_hours: hours(index("playtime"))?,
                service: text(index("service"))?,
                service_id: text(index("service_id"))?,
                discord_id: text(index("discord_id"))?,
                categories: game_categories,
            })
        })
        .map_err(classify_sql)?;

    let mut games = Vec::new();
    for g in rows {
        games.push(g.map_err(classify_sql)?);
    }
    Ok(games)
}

/// Lit les catégories et leurs associations. Les deux tables sont optionnelles : une base plus
/// ancienne donne une liste vide, jamais une erreur ni une catégorie inventée.
fn read_categories(conn: &Connection) -> Result<Vec<GameCategory>, DiscoveryError> {
    let has_categories = has_table(conn, "categories")?;
    let has_links = has_table(conn, "games_categories")?;
    if !has_categories || !has_links {
        return Ok(Vec::new());
    }
    let mut stmt = conn
        .prepare("SELECT id, name FROM categories ORDER BY id")
        .map_err(classify_sql)?;
    let names = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(classify_sql)?;
    let mut categories = Vec::new();
    for entry in names {
        let (id, name) = entry.map_err(classify_sql)?;
        categories.push(GameCategory {
            id,
            name,
            game_ids: Vec::new(),
        });
    }
    let mut stmt = conn
        .prepare("SELECT game_id, category_id FROM games_categories")
        .map_err(classify_sql)?;
    let links = stmt
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))
        .map_err(classify_sql)?;
    for link in links {
        let (game_id, category_id) = link.map_err(classify_sql)?;
        if let Some(category) = categories.iter_mut().find(|c| c.id == category_id) {
            if !category.game_ids.contains(&game_id) {
                category.game_ids.push(game_id);
            }
        }
    }
    Ok(categories)
}

fn has_table(conn: &Connection, table: &str) -> Result<bool, DiscoveryError> {
    if !table
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Ok(false);
    }
    let exists = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
            [table],
            |_| Ok(true),
        )
        .optional()
        .map_err(classify_sql)?;
    Ok(exists.unwrap_or(false))
}

/// Renomme un jeu : `UPDATE games SET name = ?1 WHERE id = ?2`.
///
/// C'est la seule écriture faite dans `pga.db`. `slug`, `configpath` et tous les autres champs
/// restent inchangés : aucun fichier n'est renommé, aucun jeu n'est déplacé.
///
/// Le nom est refusé s'il est vide, plus long que 255 caractères ou s'il contient un caractère
/// de contrôle. Un identifiant absent est une erreur explicite, jamais un succès silencieux.
pub fn rename_game(path: &Path, id: i64, name: &str) -> Result<(), DiscoveryError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 255 || name.chars().any(|c| c.is_control()) {
        return Err(DiscoveryError::QueryFailed("nom de jeu refusé".into()));
    }
    if !path.is_file() {
        return Err(DiscoveryError::Missing);
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags).map_err(classify_sql)?;
    conn.busy_timeout(DB_BUSY_TIMEOUT)
        .map_err(|e| DiscoveryError::QueryFailed(e.to_string()))?;
    let changed = conn
        .execute(
            "UPDATE games SET name = ?1 WHERE id = ?2",
            rusqlite::params![name, id],
        )
        .map_err(classify_sql)?;
    if changed == 0 {
        return Err(DiscoveryError::QueryFailed(format!("jeu {id} absent")));
    }
    Ok(())
}

fn table_columns(conn: &Connection) -> Result<Vec<String>, DiscoveryError> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(games)")
        .map_err(classify_sql)?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(classify_sql)?;
    let mut out = Vec::new();
    for n in names {
        out.push(n.map_err(classify_sql)?.to_ascii_lowercase());
    }
    // Table absente ou vide : toutes les colonnes requises manquent.
    if out.is_empty() {
        return Ok(out);
    }
    Ok(out)
}

fn classify_sql(e: rusqlite::Error) -> DiscoveryError {
    match &e {
        rusqlite::Error::SqliteFailure(f, _)
            if matches!(f.code, ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) =>
        {
            DiscoveryError::Locked
        }
        _ => DiscoveryError::QueryFailed(e.to_string()),
    }
}

impl std::fmt::Display for DiscoveryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiscoveryError::Missing => write!(f, "base Lutris absente"),
            DiscoveryError::Locked => write!(f, "base Lutris verrouillée"),
            DiscoveryError::SchemaUnknown(cols) => {
                write!(
                    f,
                    "schéma Lutris inconnu, colonnes absentes : {}",
                    cols.join(", ")
                )
            }
            DiscoveryError::QueryFailed(m) => write!(f, "lecture de la base Lutris en échec : {m}"),
        }
    }
}

impl std::error::Error for DiscoveryError {}

impl From<io::Error> for DiscoveryError {
    fn from(e: io::Error) -> Self {
        DiscoveryError::QueryFailed(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn fixture_dir(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("zos-discovery-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).unwrap();
        p
    }

    /// Base synthétique : mêmes colonnes que Lutris 0.5.14, valeurs inventées.
    fn write_db(path: &Path, extra_sql: &str) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE games (
                id INTEGER PRIMARY KEY,
                name TEXT,
                sortname TEXT,
                slug TEXT,
                installer_slug TEXT,
                parent_slug TEXT,
                platform TEXT,
                runner TEXT,
                executable TEXT,
                directory TEXT,
                updated DATETIME,
                lastplayed DATETIME,
                installed INTEGER,
                installed_at DATETIME,
                year INTEGER,
                configpath TEXT,
                has_custom_banner INTEGER,
                has_custom_icon INTEGER,
                has_custom_coverart_big INTEGER,
                playtime REAL,
                hidden INTEGER,
                service TEXT,
                service_id TEXT,
                discord_id TEXT
            );",
        )
        .unwrap();
        conn.execute_batch(extra_sql).unwrap();
    }

    #[test]
    fn lecture_de_jeux_et_regles_d_installation() {
        let dir = fixture_dir("lecture");
        let db = dir.join(DB_FILE_NAME);
        write_db(
            &db,
            "INSERT INTO games (id, name, slug, runner, platform, installed, configpath, directory) VALUES
                (1, 'Celeste', 'celeste', 'wine', 'Windows', 1, 'celeste-1700000000', '/games/celeste'),
                (2, 'Celeste', 'celeste', 'wine', 'Windows', 1, NULL, '/games/celeste-2'),
                (3, 'Hollow Knight', 'hollow-knight', 'linux', 'Linux', 0, NULL, NULL);",
        );
        let games = discover(&db).unwrap();
        assert_eq!(games.len(), 3);
        // Deux lignes de même slug : identifiants distincts, aucune fusion.
        assert_eq!((games[0].id, games[1].id), (1, 2));
        assert_eq!(games[0].slug.as_deref(), Some("celeste"));
        assert!(games[0].installed, "installed=1 et configpath présent");
        assert!(
            !games[1].installed,
            "installed=1 sans configpath n'est pas installé (règle de Lutris)"
        );
        assert_eq!(games[1].config_path, None);
        assert!(!games[2].installed);
        assert_eq!(games[2].directory, None);
        assert_eq!(games[0].runner.as_deref(), Some("wine"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn toutes_les_colonnes_connues_sont_lues_sans_rien_inventer() {
        let dir = fixture_dir("colonnes");
        let db = dir.join(DB_FILE_NAME);
        write_db(
            &db,
            "INSERT INTO games (
                id, name, sortname, slug, installer_slug, parent_slug, platform, runner,
                executable, directory, updated, lastplayed, installed, installed_at, year,
                configpath, has_custom_banner, has_custom_icon, has_custom_coverart_big,
                playtime, service, service_id, discord_id
             ) VALUES (
                1, 'Jeu', 'tri', 'jeu', 'install-jeu', 'parent', 'Windows', 'wine',
                '/jeu.exe', '/jeu', '2026-01-02', 1700000000, 1, 1699999000, 2024,
                'jeu-1700000000', 1, 0, 1, 12.5, 'gog', '12345', 'discord-1'
             );",
        );
        let games = discover(&db).unwrap();
        assert_eq!(games.len(), 1);
        let g = &games[0];
        assert_eq!(KNOWN_COLUMNS.len(), 23, "schéma complet de Lutris 0.5.23");
        assert_eq!(g.sortname.as_deref(), Some("tri"));
        assert_eq!(g.installer_slug.as_deref(), Some("install-jeu"));
        assert_eq!(g.parent_slug.as_deref(), Some("parent"));
        assert_eq!(g.executable.as_deref(), Some("/jeu.exe"));
        assert_eq!(g.updated.as_deref(), Some("2026-01-02"));
        assert_eq!(g.lastplayed, Some(1700000000));
        assert_eq!(g.installed_at, Some(1699999000));
        assert_eq!(g.year, Some(2024));
        assert_eq!(g.playtime_hours, Some(12.5));
        assert_eq!(g.service.as_deref(), Some("gog"));
        assert_eq!(g.service_id.as_deref(), Some("12345"));
        assert_eq!(g.discord_id.as_deref(), Some("discord-1"));
        assert!(g.custom_banner && g.custom_coverart && !g.custom_icon);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn colonnes_absentes_restent_inconnues_sans_valeur_inventee() {
        let dir = fixture_dir("colonnes-partielles");
        let db = dir.join(DB_FILE_NAME);
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT, installed INTEGER, configpath TEXT);
             INSERT INTO games VALUES (1, 'X', 1, 'x-1');",
        )
        .unwrap();
        drop(conn);
        let g = &discover(&db).unwrap()[0];
        assert_eq!(g.sortname, None);
        assert_eq!(g.playtime_hours, None);
        assert_eq!(g.year, None);
        assert_eq!(g.service, None);
        assert!(g.categories.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn categories_favoris_et_jeux_masques_lus_sans_ecrire() {
        let dir = fixture_dir("categories");
        let db = dir.join(DB_FILE_NAME);
        write_db(
            &db,
            "CREATE TABLE categories (id INTEGER PRIMARY KEY, name TEXT UNIQUE);
             CREATE TABLE games_categories (game_id INTEGER, category_id INTEGER);
             INSERT INTO games (id, name, installed, configpath) VALUES
                 (1, 'A', 1, 'a-1'), (2, 'B', 1, 'b-2');
             INSERT INTO categories (id, name) VALUES
                 (1, '.hidden'), (2, 'favorite'), (3, 'action');
             INSERT INTO games_categories (game_id, category_id) VALUES
                 (1, 1), (1, 3), (2, 2);",
        );
        let games = discover(&db).unwrap();
        assert!(games[0].is_hidden(), "catégorie .hidden réservée");
        assert!(!games[0].is_favorite());
        assert_eq!(
            games[0].categories,
            vec![".hidden".to_owned(), "action".to_owned()]
        );
        assert!(games[1].is_favorite(), "catégorie favorite réservée");
        assert!(!games[1].is_hidden());
        let before = fs::read(&db).unwrap();
        let _ = discover(&db).unwrap();
        assert_eq!(before, fs::read(&db).unwrap(), "lecture seule");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn base_absente() {
        let dir = fixture_dir("absente");
        let r = discover(&dir.join(DB_FILE_NAME));
        assert_eq!(r, Err(DiscoveryError::Missing));
        assert_eq!(r.unwrap_err().code(), "DatabaseMissing");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn schema_sans_colonne_requise_refuse_sans_ecriture() {
        let dir = fixture_dir("schema");
        let db = dir.join(DB_FILE_NAME);
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT);
             INSERT INTO games (id, name) VALUES (1, 'X');",
        )
        .unwrap();
        drop(conn);
        let before = fs::read(&db).unwrap();
        let r = discover(&db);
        let after = fs::read(&db).unwrap();
        assert_eq!(
            r,
            Err(DiscoveryError::SchemaUnknown(vec![
                "installed".into(),
                "configpath".into()
            ]))
        );
        assert_eq!(before, after, "la base n'est jamais modifiée");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn base_verrouillee_signalee() {
        let dir = fixture_dir("verrou");
        let db = dir.join(DB_FILE_NAME);
        write_db(
            &db,
            "INSERT INTO games (id, name, installed, configpath) VALUES (1, 'X', 1, 'x-1');",
        );
        let writer = Connection::open(&db).unwrap();
        writer.execute_batch("BEGIN EXCLUSIVE;").unwrap();
        let r = discover_with_timeout(&db, Duration::from_millis(50));
        writer.execute_batch("ROLLBACK;").unwrap();
        assert_eq!(r, Err(DiscoveryError::Locked));
        // Après relâchement, la lecture réussit : aucun état bloqué persistant.
        assert_eq!(discover(&db).unwrap().len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn base_non_inscriptible_lue_quand_meme() {
        // La lecture seule doit fonctionner sur un fichier en 0400 : preuve qu'aucune écriture n'est tentée.
        let dir = fixture_dir("lecture-seule");
        let db = dir.join(DB_FILE_NAME);
        write_db(
            &db,
            "INSERT INTO games (id, name, installed, configpath) VALUES (7, 'X', 1, 'x-1');",
        );
        fs::set_permissions(&db, fs::Permissions::from_mode(0o400)).unwrap();
        let games = discover(&db).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, 7);
        fs::set_permissions(&db, fs::Permissions::from_mode(0o600)).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_dir_utilise_quand_le_dossier_existe() {
        // `~/.config/lutris` existe déjà : Lutris 0.5.23 le garde, surcharge comprise.
        let env = crate::fakes::FakeEnv::default()
            .with_var("HOME", "/home/u")
            .with_dir("/home/u/.config/lutris")
            .with_file(
                "/home/u/.config/lutris/lutris.conf",
                "[lutris]\npga_path = /srv/lutris/pga.db\n",
            );
        let paths = LutrisPaths::resolve(&env).unwrap();
        assert_eq!(paths.config_dir, PathBuf::from("/home/u/.config/lutris"));
        assert_eq!(paths.data_dir, PathBuf::from("/home/u/.local/share/lutris"));
        assert_eq!(
            paths.games_dir(),
            PathBuf::from("/home/u/.config/lutris/games")
        );
        assert_eq!(
            paths.coverart_dir(),
            PathBuf::from("/home/u/.local/share/lutris/coverart")
        );
        assert_eq!(paths.db_path, PathBuf::from("/srv/lutris/pga.db"));
    }

    #[test]
    fn renommage_change_uniquement_le_nom() {
        let dir = fixture_dir("renommage");
        let db = dir.join(DB_FILE_NAME);
        write_db(
            &db,
            "INSERT INTO games (id, name, slug, installed, configpath) VALUES
                (1, 'Celeste', 'celeste', 1, 'celeste-1'),
                (2, 'Hollow', 'hollow', 1, 'hollow-1');",
        );
        rename_game(&db, 1, "  Celeste 2  ").unwrap();
        let games = discover(&db).unwrap();
        assert_eq!(games[0].name, "Celeste 2");
        // Aucun autre champ ne bouge : ni fichier renommé, ni slug changé.
        assert_eq!(games[0].slug.as_deref(), Some("celeste"));
        assert_eq!(games[0].config_path.as_deref(), Some("celeste-1"));
        assert_eq!(games[1].name, "Hollow");

        // Identifiant absent, nom vide, caractère de contrôle : erreur explicite.
        assert!(rename_game(&db, 99, "X").is_err());
        assert!(rename_game(&db, 1, "   ").is_err());
        assert!(rename_game(&db, 1, "a\nb").is_err());
        assert_eq!(discover(&db).unwrap()[0].name, "Celeste 2");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn illustrations_personnelles_lues() {
        let dir = fixture_dir("art");
        let db = dir.join(DB_FILE_NAME);
        write_db(
            &db,
            "INSERT INTO games (id, name, installed, configpath, has_custom_icon,
                has_custom_banner, has_custom_coverart_big)
             VALUES (1, 'A', 1, 'a-1', 1, 0, 1);",
        );
        let games = discover(&db).unwrap();
        assert!(games[0].custom_icon);
        assert!(!games[0].custom_banner);
        assert!(games[0].custom_coverart);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn repli_config_vers_data_quand_le_dossier_config_absent() {
        // Règle de `paths.py` 0.5.23 : sans `~/.config/lutris`, CFG_DIR = `~/.local/share/lutris`.
        let env = crate::fakes::FakeEnv::default().with_var("HOME", "/home/u");
        let paths = LutrisPaths::resolve(&env).unwrap();
        assert_eq!(
            paths.config_dir,
            PathBuf::from("/home/u/.local/share/lutris")
        );
        assert_eq!(
            paths.db_path,
            PathBuf::from("/home/u/.local/share/lutris/pga.db")
        );

        // Un `lutris.conf` posé dans le dossier de données est bien lu : c'est celui de Lutris
        // dans ce cas, et non celui du dossier `.config`.
        let env = crate::fakes::FakeEnv::default()
            .with_var("HOME", "/home/u")
            .with_file(
                "/home/u/.local/share/lutris/lutris.conf",
                "[lutris]\npga_path = /data/lutris.db\n",
            )
            .with_file(
                "/home/u/.config/lutris/lutris.conf",
                "[lutris]\npga_path = /mauvais/lutris.db\n",
            );
        let paths = LutrisPaths::resolve(&env).unwrap();
        assert_eq!(
            paths.config_dir,
            PathBuf::from("/home/u/.local/share/lutris")
        );
        assert_eq!(paths.db_path, PathBuf::from("/data/lutris.db"));
    }

    #[test]
    fn repli_avec_xdg_et_dossier_config_present() {
        let env = crate::fakes::FakeEnv::default()
            .with_var("HOME", "/home/u")
            .with_var("XDG_DATA_HOME", "/data")
            .with_var("XDG_CONFIG_HOME", "/conf")
            .with_dir("/conf/lutris");
        let paths = LutrisPaths::resolve(&env).unwrap();
        assert_eq!(paths.config_dir, PathBuf::from("/conf/lutris"));
        assert_eq!(paths.db_path, PathBuf::from("/data/lutris/pga.db"));

        // XDG prioritaire, dossier absent : repli sur `$XDG_DATA_HOME/lutris`.
        let env = crate::fakes::FakeEnv::default()
            .with_var("HOME", "/home/u")
            .with_var("XDG_DATA_HOME", "/data")
            .with_var("XDG_CONFIG_HOME", "/conf");
        let paths = LutrisPaths::resolve(&env).unwrap();
        assert_eq!(paths.config_dir, PathBuf::from("/data/lutris"));
        assert_eq!(paths.db_path, PathBuf::from("/data/lutris/pga.db"));

        // HOME absent : aucune résolution inventée.
        assert_eq!(
            LutrisPaths::resolve(&crate::fakes::FakeEnv::default()),
            None
        );
    }

    #[test]
    fn surcharge_relative_ignoree() {
        let env = crate::fakes::FakeEnv::default()
            .with_var("HOME", "/home/u")
            .with_dir("/home/u/.config/lutris")
            .with_file(
                "/home/u/.config/lutris/lutris.conf",
                "[autre]\npga_path = /x.db\n[lutris]\npga_path = relatif.db\n",
            );
        let paths = LutrisPaths::resolve(&env).unwrap();
        assert_eq!(
            paths.db_path,
            PathBuf::from("/home/u/.local/share/lutris/pga.db")
        );
    }

    #[test]
    fn surcharge_vide_ignoree() {
        let env = crate::fakes::FakeEnv::default()
            .with_var("HOME", "/home/u")
            .with_dir("/home/u/.config/lutris")
            .with_file(
                "/home/u/.config/lutris/lutris.conf",
                "[lutris]\npga_path =\n",
            );
        let paths = LutrisPaths::resolve(&env).unwrap();
        assert_eq!(
            paths.db_path,
            PathBuf::from("/home/u/.local/share/lutris/pga.db")
        );
    }

    #[test]
    fn analyse_de_lutris_conf() {
        assert_eq!(
            pga_path_from_conf("[lutris]\npga_path = /a/pga.db\n"),
            Some(PathBuf::from("/a/pga.db"))
        );
        assert_eq!(
            pga_path_from_conf("[lutris]\npga_path: /a/pga.db\n"),
            Some(PathBuf::from("/a/pga.db"))
        );
        assert_eq!(
            pga_path_from_conf("# [lutris]\n[lutris]\n# pga_path = /x\nfoo = 1\n"),
            None
        );
        assert_eq!(pga_path_from_conf("[autre]\npga_path = /a\n"), None);
        assert_eq!(pga_path_from_conf("pga_path = /a\n"), None);
    }
}
