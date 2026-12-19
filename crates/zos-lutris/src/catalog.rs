//! Inventaire des runners, runtimes et dépendances de Lutris 0.5.23.
//!
//! Tout est **lecture seule** : listing de dossiers, fichiers JSON du paquet et commandes de
//! requête bornées via `CommandRunner`. Aucun programme n'est exécuté avec un shell, aucun fichier
//! n'est modifié. Un runner est dit installé seulement quand une preuve vérifiable existe (binaire
//! trouvé, dossier utilisateur présent, ou règle explicite du code de Lutris).
//!
//! Sources vérifiées : `runners/__init__.py:3-40`, `runners/json.py:14-17`,
//! `runners/runner.py:581-591`, `runners/linux.py:118-120`, `settings.py:30-32`,
//! `runtime.py:34-40`, `util/linux.py:29-87,265-267`, `sysoptions.py:170-178,383-391`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::discovery::{setting_from_conf, LutrisPaths, CONF_FILE_NAME};
use crate::env::{find_executable, Environment};
use crate::runner::CommandRunner;

/// Délai d'une requête de version : aucune commande n'est laissée sans borne.
pub const VERSION_TIMEOUT: Duration = Duration::from_secs(3);

/// Dossier système des runners JSON sur Debian/Ubuntu (`datapath.py` de Lutris 0.5.23).
pub const SYSTEM_JSON_DIR: &str = "/usr/share/lutris/json";
/// Dossier des modules runners du paquet Python.
pub const SYSTEM_PYTHON_RUNNERS: &str = "/usr/lib/python3/dist-packages/lutris/runners";
/// Repli possible sur une installation sans `dist-packages`.
pub const FALLBACK_PYTHON_RUNNERS: &str = "/usr/lib/lutris/runners";

/// Outils dont la présence conditionne des options réelles de Lutris 0.5.23.
pub const DEPENDENCY_NAMES: &[&str] = &[
    "wine",
    "flatpak",
    "gamemoderun",
    "mangohud",
    "vulkaninfo",
    "glxinfo",
    "xrandr",
    "lspci",
    "7z",
    "p7zip",
    "winetricks",
];

/// Origine d'une définition de runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerSource {
    /// Module Python du paquet (`runners/<nom>.py`).
    Python,
    /// Définition JSON injectée au démarrage (`/usr/share/lutris/json/<nom>.json`).
    Json,
}

impl RunnerSource {
    pub fn as_str(self) -> &'static str {
        match self {
            RunnerSource::Python => "python",
            RunnerSource::Json => "json",
        }
    }
}

/// Définition trouvée dans les fichiers de Lutris, sans déduction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerDefinition {
    pub name: String,
    pub source: RunnerSource,
    pub human_name: Option<String>,
    pub runner_executable: Option<String>,
}

/// Runner et état d'installation vérifié.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runner {
    pub definition: RunnerDefinition,
    pub installed: bool,
    /// Version lue sur une commande réelle. `None` si aucune commande fiable n'est disponible.
    pub version: Option<String>,
}

/// Composant du runtime présent dans `<DATA_DIR>/runtime`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeComponent {
    pub name: String,
    pub path: PathBuf,
    /// Nom du sous-dossier de version, quand il est unique et reconnaissable.
    pub version: Option<String>,
}

/// Outil système dont l'exécutable a été trouvé ou non.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub name: String,
    pub available: bool,
    pub path: Option<PathBuf>,
}

fn conf_setting(env: &dyn Environment, paths: &LutrisPaths, key: &str) -> Option<PathBuf> {
    let content = env.read_file(&paths.config_dir.join(CONF_FILE_NAME)).ok()?;
    setting_from_conf(&content, key).map(PathBuf::from)
}

fn runner_dir(env: &dyn Environment, paths: &LutrisPaths) -> PathBuf {
    conf_setting(env, paths, "runner_dir")
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| paths.data_dir.join("runners"))
}

fn runtime_dir(env: &dyn Environment, paths: &LutrisPaths) -> PathBuf {
    conf_setting(env, paths, "runtime_dir")
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| paths.data_dir.join("runtime"))
}

fn json_name(path: &Path, content: &str) -> Option<RunnerDefinition> {
    let fallback = path.file_stem()?.to_str()?.to_owned();
    if fallback.is_empty() || fallback == "__init__" {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(content).ok()?;
    let name = value
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(&fallback)
        .to_owned();
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    let string = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .filter(|s| !s.is_empty())
    };
    Some(RunnerDefinition {
        name,
        source: RunnerSource::Json,
        human_name: string("human_name"),
        runner_executable: string("runner_executable"),
    })
}

fn python_definition(path: &Path) -> Option<RunnerDefinition> {
    let name = path.file_stem()?.to_str()?.to_owned();
    if name.is_empty() || name == "__init__" {
        return None;
    }
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(RunnerDefinition {
        name,
        source: RunnerSource::Python,
        human_name: None,
        runner_executable: None,
    })
}

/// Liste les définitions visibles sur cette machine. Doublons fusionnés par nom ; une définition
/// JSON remplace la définition Python du même nom pour les libellés, sans changer le nom.
pub fn discover_definitions(env: &dyn Environment, paths: &LutrisPaths) -> Vec<RunnerDefinition> {
    let user = runner_dir(env, paths);
    let mut found: BTreeMap<String, RunnerDefinition> = BTreeMap::new();
    for dir in [
        PathBuf::from(SYSTEM_PYTHON_RUNNERS),
        PathBuf::from(FALLBACK_PYTHON_RUNNERS),
        user.clone(),
    ] {
        for path in env.list_dir(&dir) {
            if path.extension().and_then(|e| e.to_str()) != Some("py") {
                continue;
            }
            if let Some(def) = python_definition(&path) {
                found.entry(def.name.clone()).or_insert(def);
            }
        }
    }
    for dir in [PathBuf::from(SYSTEM_JSON_DIR), user.join("json")] {
        for path in env.list_dir(&dir) {
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(content) = env.read_file(&path) else {
                continue;
            };
            if let Some(def) = json_name(&path, &content) {
                found.insert(def.name.clone(), def);
            }
        }
    }
    found.into_values().collect()
}

/// Version Wine lue par `wine --version`, sans shell et avec sortie bornée par `CommandRunner`.
pub fn wine_version(runner: &dyn CommandRunner) -> Option<String> {
    match runner.run("wine", &["--version"], VERSION_TIMEOUT) {
        Ok(output) if output.status == 0 => {
            let version = output.stdout.trim();
            if version.is_empty() || version.len() > 128 {
                None
            } else {
                Some(version.to_owned())
            }
        }
        _ => None,
    }
}

/// Détecte les runners installés. Les versions ne sont affichées que lorsqu'elles ont été lues.
pub fn discover_runners(
    env: &dyn Environment,
    commands: &dyn CommandRunner,
    paths: &LutrisPaths,
) -> Vec<Runner> {
    let user_dir = runner_dir(env, paths);
    let version = wine_version(commands);
    discover_definitions(env, paths)
        .into_iter()
        .map(|definition| {
            let name = definition.name.as_str();
            let installed = match name {
                // Règle explicite de runners/linux.py:118-120.
                "linux" => true,
                "wine" => find_executable(env, "wine").is_some(),
                "flatpak" => find_executable(env, "flatpak").is_some(),
                _ => env.is_dir(&user_dir.join(name)),
            };
            Runner {
                installed,
                version: if installed && name == "wine" {
                    version.clone()
                } else {
                    None
                },
                definition,
            }
        })
        .collect()
}

/// Liste les composants du runtime. La version n'est déduite que d'un sous-dossier unique dont le
/// nom ressemble à une version ; aucun fichier `*_versions.json` (cache de l'API GitHub) n'est lu.
pub fn discover_runtimes(env: &dyn Environment, paths: &LutrisPaths) -> Vec<RuntimeComponent> {
    let root = runtime_dir(env, paths);
    let mut out = Vec::new();
    for path in env.list_dir(&root) {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.is_empty() || name.starts_with('.') {
            continue;
        }
        let children = env.list_dir(&path);
        let versions: Vec<String> = children
            .iter()
            .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
            .filter(|n| {
                !n.is_empty()
                    && n.len() <= 32
                    && (n.starts_with('v')
                        && n[1..].bytes().next().is_some_and(|b| b.is_ascii_digit())
                        || n.bytes().next().is_some_and(|b| b.is_ascii_digit()))
            })
            .map(str::to_owned)
            .collect();
        let version = if versions.len() == 1 {
            Some(versions[0].clone())
        } else {
            None
        };
        out.push(RuntimeComponent {
            name: name.to_owned(),
            path,
            version,
        });
    }
    out
}

/// Présence des outils système. Aucun outil absent n'est inventé : `path` vaut `None`.
pub fn discover_dependencies(env: &dyn Environment) -> Vec<Dependency> {
    DEPENDENCY_NAMES
        .iter()
        .map(|name| {
            let found = find_executable(env, name);
            Dependency {
                name: (*name).to_owned(),
                available: found.is_some(),
                path: found,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::{FakeEnv, FakeRunner};
    use crate::runner::RunError;

    fn paths() -> LutrisPaths {
        LutrisPaths {
            config_dir: PathBuf::from("/home/u/.local/share/lutris"),
            data_dir: PathBuf::from("/home/u/.local/share/lutris"),
            db_path: PathBuf::from("/home/u/.local/share/lutris/pga.db"),
            data_home: PathBuf::from("/home/u/.local/share"),
        }
    }

    #[test]
    fn definitions_python_et_json_sans_duplicata() {
        let env = FakeEnv::default()
            .with_entries(
                SYSTEM_PYTHON_RUNNERS,
                &["wine.py", "linux.py", "__init__.py", "notes.txt"],
            )
            .with_entries(
                SYSTEM_JSON_DIR,
                &["86box.json", "citra.json", "invalid.json"],
            )
            .with_file(
                "/usr/share/lutris/json/86box.json",
                r#"{"name":"86box","human_name":"86Box","runner_executable":"86box.AppImage"}"#,
            )
            .with_file("/usr/share/lutris/json/citra.json", r#"{"name":"citra"}"#)
            .with_file("/usr/share/lutris/json/invalid.json", "pas du json");
        let defs = discover_definitions(&env, &paths());
        assert_eq!(defs.len(), 4);
        assert_eq!(defs[0].name, "86box");
        assert_eq!(defs[0].source, RunnerSource::Json);
        assert_eq!(defs[0].human_name.as_deref(), Some("86Box"));
        assert_eq!(defs[1].name, "citra");
        assert_eq!(defs[2].name, "linux");
        assert_eq!(defs[2].source, RunnerSource::Python);
        assert_eq!(defs[3].name, "wine");
    }

    #[test]
    fn installation_verifiee_et_version_lue() {
        let env = FakeEnv::default()
            .with_entries(
                SYSTEM_PYTHON_RUNNERS,
                &["linux.py", "wine.py", "flatpak.py"],
            )
            .with_entries(SYSTEM_JSON_DIR, &["86box.json", "citra.json"])
            .with_file("/usr/share/lutris/json/86box.json", r#"{"name":"86box"}"#)
            .with_file("/usr/share/lutris/json/citra.json", r#"{"name":"citra"}"#)
            .with_dir("/home/u/.local/share/lutris/runners/86box")
            .with_file("/usr/bin/wine", "binaire");
        let mut env = env;
        env.executables.insert(
            PathBuf::from("/usr/bin/wine"),
            PathBuf::from("/usr/bin/wine"),
        );
        env.path_dirs.push(PathBuf::from("/usr/bin"));
        let commands = FakeRunner::new().respond("wine --version", 0, "wine-11.0\n");
        let runners = discover_runners(&env, &commands, &paths());
        let by_name = |name: &str| runners.iter().find(|r| r.definition.name == name).unwrap();
        assert!(by_name("linux").installed, "règle de linux.py");
        assert!(by_name("wine").installed);
        assert_eq!(by_name("wine").version.as_deref(), Some("wine-11.0"));
        assert!(!by_name("flatpak").installed, "aucun binaire simulé");
        assert!(by_name("86box").installed, "dossier runner utilisateur");
        assert!(!by_name("citra").installed);
    }

    #[test]
    fn version_wine_refusee_si_commande_en_echec() {
        let commands = FakeRunner::new().fail("wine --version", RunError::NotFound);
        assert_eq!(wine_version(&commands), None);
        let commands = FakeRunner::new().respond("wine --version", 0, "");
        assert_eq!(wine_version(&commands), None);
    }

    #[test]
    fn runtimes_et_dependances_sans_invention() {
        let env = FakeEnv::default()
            .with_entries(
                "/home/u/.local/share/lutris/runtime",
                &["dxvk", "winetricks", "network-tools"],
            )
            .with_entries("/home/u/.local/share/lutris/runtime/dxvk", &["v2.6.2"])
            .with_file("/usr/bin/wine", "binaire")
            .with_file("/usr/bin/gamemoderun", "binaire");
        let mut env = env;
        env.executables.insert(
            PathBuf::from("/usr/bin/wine"),
            PathBuf::from("/usr/bin/wine"),
        );
        env.executables.insert(
            PathBuf::from("/usr/bin/gamemoderun"),
            PathBuf::from("/usr/bin/gamemoderun"),
        );
        env.path_dirs.push(PathBuf::from("/usr/bin"));
        let runtimes = discover_runtimes(&env, &paths());
        let dxvk = runtimes.iter().find(|r| r.name == "dxvk").unwrap();
        assert_eq!(dxvk.version.as_deref(), Some("v2.6.2"));
        assert_eq!(
            runtimes
                .iter()
                .find(|r| r.name == "winetricks")
                .unwrap()
                .version,
            None
        );
        assert_eq!(runtimes.len(), 3);
        let deps = discover_dependencies(&env);
        assert!(deps.iter().find(|d| d.name == "wine").unwrap().available);
        assert!(
            deps.iter()
                .find(|d| d.name == "gamemoderun")
                .unwrap()
                .available
        );
        assert!(
            !deps
                .iter()
                .find(|d| d.name == "mangohud")
                .unwrap()
                .available
        );
    }
}
