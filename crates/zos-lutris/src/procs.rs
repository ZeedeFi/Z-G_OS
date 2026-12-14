//! Observation des processus par lecture de `/proc`. **Lecture seule** : aucun fichier de `/proc`
//! n'est écrit, aucun signal n'est envoyé, aucun processus n'est adopté.
//!
//! Deux usages :
//! - détecter une instance Lutris déjà lancée (elle transmettrait notre commande par le bus de
//!   session, et le jeu deviendrait invisible pour Z-OS_API) ;
//! - retrouver le vrai processus du jeu par son ancre `LUTRIS_GAME_UUID`, posée par Lutris sur la
//!   commande du jeu (`command.py:121-131`, v0.5.14).
//!
//! La racine est un paramètre : les tests utilisent une arborescence synthétique, jamais `/proc`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

/// Variable posée par Lutris sur la commande du jeu. Tous les descendants en héritent.
pub const UUID_ENV: &str = "LUTRIS_GAME_UUID";
/// Longueur maximale acceptée pour une ancre.
const UUID_MAX: usize = 64;
/// Variable posée par Lutris 0.5.23 : chemin absolu du fichier de code de retour du jeu.
pub const RETURN_CODE_ENV: &str = "LUTRIS_RETURN_CODE_FILE";
/// Nom réel utilisé par Lutris 0.5.23 : `<temp>/return-code-<uuid>`.
pub const RETURN_CODE_PREFIX: &str = "return-code-";
/// Nom utilisé par Lutris 0.5.14 : `<temp>/lutris-<uuid>`. Gardé comme repli documenté.
pub const LEGACY_EXIT_PREFIX: &str = "lutris-";

/// Valeur d'une ancre. Les caractères hors `[A-Za-z0-9-]` sont refusés : la valeur sert à
/// construire un nom de fichier temporaire.
pub fn valid_uuid(raw: &str) -> Option<&str> {
    if raw.is_empty() || raw.len() > UUID_MAX {
        return None;
    }
    if !raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    Some(raw)
}

/// Un processus tel que `/proc` le montre. Les processus disparus pendant la lecture sont ignorés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    pub uid: u32,
    pub parent: Option<u32>,
    pub cmdline: Vec<String>,
    /// Ancre `LUTRIS_GAME_UUID`, si elle est lisible et bien formée.
    pub uuid: Option<String>,
}

/// Accès à une arborescence de style `/proc`.
#[derive(Debug, Clone)]
pub struct ProcTable {
    root: PathBuf,
}

impl ProcTable {
    /// Table réelle. Le chemin `/proc` est fixe : il n'est jamais fourni par un appelant.
    pub fn system() -> Self {
        Self {
            root: PathBuf::from("/proc"),
        }
    }

    /// Table sur une racine donnée, pour les tests (arborescence synthétique).
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Numéros de processus présents, triés. Les entrées non numériques sont ignorées.
    pub fn pids(&self) -> Vec<u32> {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&self.root) else {
            return out;
        };
        for entry in entries.flatten() {
            if let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
            {
                out.push(pid);
            }
        }
        out.sort_unstable();
        out
    }

    /// Informations d'un processus. `None` s'il a disparu ou si son état est illisible.
    pub fn info(&self, pid: u32) -> Option<ProcInfo> {
        let dir = self.root.join(pid.to_string());
        let status = fs::read_to_string(dir.join("status")).ok()?;
        let uid: u32 = status_field(&status, "Uid:")
            .and_then(|v| v.split_whitespace().next().map(str::to_owned))?
            .parse()
            .ok()?;
        let parent = status_field(&status, "PPid:").and_then(|v| v.trim().parse().ok());
        let cmdline = read_args(&dir.join("cmdline"));
        let uuid = read_environ(&dir.join("environ"))
            .and_then(|env| env.get(UUID_ENV).cloned())
            .and_then(|v| valid_uuid(&v).map(str::to_owned));
        Some(ProcInfo {
            pid,
            uid,
            parent,
            cmdline,
            uuid,
        })
    }

    /// Tous les processus lisibles, triés par numéro.
    pub fn processes(&self) -> Vec<ProcInfo> {
        self.pids()
            .into_iter()
            .filter_map(|pid| self.info(pid))
            .collect()
    }

    /// Identifiant du propriétaire d'un processus.
    pub fn uid_of(&self, pid: u32) -> Option<u32> {
        self.info(pid).map(|i| i.uid)
    }

    /// Processus du même uid qui exécutent `binary` (déjà résolu). Sert à refuser un lancement
    /// quand une instance Lutris tourne déjà.
    pub fn instances(&self, binary: &Path, uid: u32, exclude: &[u32]) -> Vec<u32> {
        let mut out = Vec::new();
        for info in self.processes() {
            if info.uid != uid || exclude.contains(&info.pid) {
                continue;
            }
            if runs_binary(&info.cmdline, binary) {
                out.push(info.pid);
            }
        }
        out
    }

    /// Processus du même uid qui portent exactement cette ancre.
    pub fn pids_with_uuid(&self, uuid: &str, uid: u32) -> Vec<u32> {
        let mut out = Vec::new();
        for info in self.processes() {
            if info.uid == uid && info.uuid.as_deref() == Some(uuid) {
                out.push(info.pid);
            }
        }
        out
    }

    /// Valeur d'une variable d'environnement d'un processus. `None` si l'environnement est
    /// illisible (autre uid, zombie) ou si la variable est absente.
    pub fn env_var_of(&self, pid: u32, key: &str) -> Option<String> {
        let path = self.root.join(pid.to_string()).join("environ");
        read_environ(&path)?.get(key).cloned()
    }

    /// Premier processus porteur d'une ancre dans la descendance de `root` (par `PPid`), avec ses
    /// informations. Aucun processus étranger n'est retenu : la descendance part de notre enfant.
    pub fn anchor_info(&self, root: u32, uid: u32) -> Option<ProcInfo> {
        let procs = self.processes();
        let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for info in &procs {
            if let Some(parent) = info.parent {
                children.entry(parent).or_default().push(info.pid);
            }
        }
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        // File d'attente : parcours du plus proche au plus lointain, ordre stable par pid.
        let mut queue = VecDeque::from([root]);
        while let Some(pid) = queue.pop_front() {
            if !seen.insert(pid) {
                continue;
            }
            if let Some(info) = procs.iter().find(|i| i.pid == pid) {
                if info.uid == uid && info.uuid.is_some() {
                    return Some(info.clone());
                }
            }
            if let Some(next) = children.get(&pid) {
                queue.extend(next.iter().copied());
            }
        }
        None
    }

    /// Première ancre trouvée dans la descendance de `root`.
    pub fn uuid_in_tree(&self, root: u32, uid: u32) -> Option<String> {
        self.anchor_info(root, uid).and_then(|info| info.uuid)
    }

    /// Première ancre de la descendance, avec la valeur d'une variable d'environnement lue sur le
    /// même processus. Sert à récupérer `LUTRIS_RETURN_CODE_FILE` sans dépendre de `TMPDIR`.
    pub fn anchor_with_env(
        &self,
        root: u32,
        uid: u32,
        key: &str,
    ) -> Option<(String, Option<String>)> {
        let info = self.anchor_info(root, uid)?;
        let uuid = info.uuid?;
        let value = self.env_var_of(info.pid, key);
        Some((uuid, value))
    }

    /// `Some(pid)` si au moins un processus du même uid porte encore l'ancre.
    pub fn first_with_uuid(&self, uuid: &str, uid: u32) -> Option<u32> {
        self.pids_with_uuid(uuid, uid).into_iter().next()
    }
}

/// Chemins candidats du fichier de code de retour, dans l'ordre d'essai.
///
/// 1. le chemin exact annoncé par le jeu dans `LUTRIS_RETURN_CODE_FILE` (0.5.23). Il est accepté
///    seulement s'il est absolu, sans `..`, et si son nom est exactement `return-code-<uuid>` ;
///    `TMPDIR` peut ainsi différer entre notre processus et le jeu ;
/// 2. `<temp>/return-code-<uuid>` (nom par défaut de 0.5.23) ;
/// 3. `<temp>/lutris-<uuid>` (nom de 0.5.14, repli documenté).
///
/// Une liste vide signifie que l'ancre est invalide : aucun chemin n'est inventé.
pub fn return_code_paths(temp_dir: &Path, uuid: &str, from_env: Option<&str>) -> Vec<PathBuf> {
    let Some(uuid) = valid_uuid(uuid) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(path) = from_env.and_then(|raw| announced_return_code_path(raw, uuid)) {
        out.push(path);
    }
    for name in [
        format!("{RETURN_CODE_PREFIX}{uuid}"),
        format!("{LEGACY_EXIT_PREFIX}{uuid}"),
    ] {
        let path = temp_dir.join(name);
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// Contrôle du chemin annoncé par `LUTRIS_RETURN_CODE_FILE`. Refusé si relatif, s'il contient `..`,
/// ou si son nom ne correspond pas à l'ancre : le fichier lu reste celui de ce jeu.
fn announced_return_code_path(raw: &str, uuid: &str) -> Option<PathBuf> {
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return None;
    }
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    if name != format!("{RETURN_CODE_PREFIX}{uuid}") {
        return None;
    }
    Some(path)
}

/// Code de retour écrit par Lutris.
///
/// `None` si aucun fichier candidat n'existe (Lutris l'efface après lecture), s'il est illisible ou
/// non numérique : le code n'est jamais inventé.
pub fn exit_code(temp_dir: &Path, uuid: &str, from_env: Option<&str>) -> Option<i32> {
    for path in return_code_paths(temp_dir, uuid, from_env) {
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(code) = text.trim().parse::<i32>() {
                return Some(code);
            }
        }
    }
    None
}

fn status_field<'a>(status: &'a str, key: &str) -> Option<&'a str> {
    status
        .lines()
        .find_map(|line| line.strip_prefix(key).map(str::trim))
}

fn read_args(path: &Path) -> Vec<String> {
    match fs::read(path) {
        Ok(raw) => raw
            .split(|b| *b == 0)
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn read_environ(path: &Path) -> Option<BTreeMap<String, String>> {
    let raw = fs::read(path).ok()?;
    if raw.is_empty() {
        // Environnement illisible (processus d'un autre uid, zombie) : ne pas deviner.
        return None;
    }
    let mut map = BTreeMap::new();
    for part in raw.split(|b| *b == 0) {
        if part.is_empty() {
            continue;
        }
        let lossy = String::from_utf8_lossy(part);
        if let Some((k, v)) = lossy.split_once('=') {
            map.insert(k.to_owned(), v.to_owned());
        }
    }
    Some(map)
}

/// Vrai si l'un des premiers arguments est le binaire attendu. Un script Lutris lancé par
/// `python3` porte le binaire en deuxième argument : deux positions sont regardées.
fn runs_binary(cmdline: &[String], binary: &Path) -> bool {
    cmdline.iter().take(2).any(|arg| {
        let path = Path::new(arg);
        path == binary || fs::canonicalize(path).map(|p| p == binary).unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn temp(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("zos-procs-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).unwrap();
        p
    }

    fn write_proc(root: &Path, pid: u32, ppid: u32, uid: u32, argv: &[&str], env: &[(&str, &str)]) {
        let dir = root.join(pid.to_string());
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("status"),
            format!(
                "Name:\tfake\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\nGid:\t{uid}\t{uid}\t{uid}\t{uid}\nPPid:\t{ppid}\n"
            ),
        )
        .unwrap();
        let mut cmd = Vec::new();
        for a in argv {
            cmd.extend_from_slice(a.as_bytes());
            cmd.push(0);
        }
        fs::write(dir.join("cmdline"), &cmd).unwrap();
        let mut raw = Vec::new();
        for (k, v) in env {
            raw.extend_from_slice(format!("{k}={v}").as_bytes());
            raw.push(0);
        }
        fs::write(dir.join("environ"), &raw).unwrap();
    }

    #[test]
    fn ancres_acceptees_ou_refusees() {
        assert_eq!(
            valid_uuid("9f0c1f6e-0e4e-4b4a-9f1e-1d2c3b4a5e6f"),
            Some("9f0c1f6e-0e4e-4b4a-9f1e-1d2c3b4a5e6f")
        );
        for raw in [
            "",
            "../etc/passwd",
            "abc/def",
            "abc\0def",
            "abc def",
            &"a".repeat(65),
        ] {
            assert_eq!(valid_uuid(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn arborescence_synthetique_lue_sans_erreur() {
        let root = temp("lecture");
        write_proc(&root, 10, 1, 1000, &["/usr/bin/lutris"], &[("HOME", "/h")]);
        write_proc(
            &root,
            11,
            10,
            1000,
            &["/usr/bin/wine", "game.exe"],
            &[(UUID_ENV, "uuid-jeu")],
        );
        // Entrée non numérique : ignorée.
        fs::create_dir_all(root.join("self")).unwrap();

        let table = ProcTable::at(&root);
        assert_eq!(table.pids(), vec![10, 11]);
        let info = table.info(10).unwrap();
        assert_eq!(info.uid, 1000);
        assert_eq!(info.parent, Some(1));
        assert_eq!(info.cmdline, vec!["/usr/bin/lutris".to_owned()]);
        assert!(info.uuid.is_none());
        assert_eq!(table.uid_of(11), Some(1000));
        assert!(table.info(99).is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ancre_retrouvee_dans_la_descendance_seulement() {
        let root = temp("descendance");
        write_proc(&root, 100, 1, 1000, &["/usr/bin/lutris"], &[]);
        write_proc(
            &root,
            101,
            100,
            1000,
            &["/usr/bin/lutris-wrapper"],
            &[(UUID_ENV, "notre-jeu")],
        );
        write_proc(
            &root,
            102,
            101,
            1000,
            &["/usr/bin/wine-preloader"],
            &[(UUID_ENV, "notre-jeu")],
        );
        // Autre jeu, hors de notre descendance : jamais retenu.
        write_proc(
            &root,
            200,
            1,
            1000,
            &["/usr/bin/wine-preloader"],
            &[(UUID_ENV, "autre-jeu")],
        );
        let table = ProcTable::at(&root);
        assert_eq!(table.uuid_in_tree(100, 1000), Some("notre-jeu".to_owned()));
        assert_eq!(table.uuid_in_tree(102, 1000), Some("notre-jeu".to_owned()));
        assert_eq!(
            table.pids_with_uuid("notre-jeu", 1000),
            vec![101, 102],
            "les deux processus portent l'ancre"
        );
        assert_eq!(table.pids_with_uuid("autre-jeu", 1000), vec![200]);
        // Mauvais uid : rien n'est retenu.
        assert!(table.pids_with_uuid("notre-jeu", 1001).is_empty());
        assert_eq!(table.uuid_in_tree(100, 1001), None);
        assert!(table.uuid_in_tree(999, 1000).is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn instance_detectee_par_le_chemin_du_binaire() {
        let root = temp("instance");
        let bin = root.join("lutris");
        fs::write(&bin, b"#!/bin/sh\n").unwrap();
        write_proc(&root, 300, 1, 1000, &[bin.to_str().unwrap()], &[]);
        // Lancement par l'interpréteur : le binaire est le deuxième argument.
        write_proc(
            &root,
            301,
            1,
            1000,
            &["/usr/bin/python3", bin.to_str().unwrap()],
            &[],
        );
        write_proc(&root, 302, 1, 1000, &["/usr/bin/autre"], &[]);
        let table = ProcTable::at(&root);
        let found = table.instances(&bin, 1000, &[]);
        assert_eq!(found, vec![300, 301]);
        assert!(table.instances(&bin, 1000, &[300, 301]).is_empty());
        assert!(table.instances(&bin, 1001, &[]).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn code_de_retour_lu_ou_absent() {
        let root = temp("code");
        assert_eq!(exit_code(&root, "uuid-jeu", None), None, "fichier absent");

        // Nom par défaut de 0.5.23.
        let current = root.join(format!("{RETURN_CODE_PREFIX}uuid-jeu"));
        fs::write(&current, b"3\n").unwrap();
        assert_eq!(
            return_code_paths(&root, "uuid-jeu", None)[0],
            current,
            "return-code-<uuid> essayé en premier"
        );
        assert_eq!(exit_code(&root, "uuid-jeu", None), Some(3));

        // Ancien nom de 0.5.14, utilisé quand le nouveau fichier manque.
        fs::remove_file(&current).unwrap();
        fs::write(root.join(format!("{LEGACY_EXIT_PREFIX}uuid-jeu")), b"4\n").unwrap();
        assert_eq!(exit_code(&root, "uuid-jeu", None), Some(4));

        // Contenu non numérique : rien n'est inventé, on passe au candidat suivant.
        fs::write(&current, b"pas un nombre").unwrap();
        assert_eq!(exit_code(&root, "uuid-jeu", None), Some(4));
        fs::write(root.join(format!("{LEGACY_EXIT_PREFIX}uuid-jeu")), b"x").unwrap();
        assert_eq!(exit_code(&root, "uuid-jeu", None), None);

        // Ancre invalide : aucun chemin construit, donc aucune lecture.
        assert!(return_code_paths(&root, "../x", None).is_empty());
        assert_eq!(exit_code(&root, "../x", None), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn chemin_annonce_par_le_jeu_prioritaire() {
        let root = temp("code-annonce");
        let elsewhere = root.join("autre-tmp");
        fs::create_dir_all(&elsewhere).unwrap();
        let announced = elsewhere.join(format!("{RETURN_CODE_PREFIX}uuid-jeu"));
        fs::write(&announced, b"7\n").unwrap();
        // Un fichier dans notre propre `temp_dir` ne doit pas gagner.
        fs::write(root.join(format!("{RETURN_CODE_PREFIX}uuid-jeu")), b"1\n").unwrap();

        let paths = return_code_paths(&root, "uuid-jeu", announced.to_str());
        assert_eq!(paths[0], announced);
        assert_eq!(exit_code(&root, "uuid-jeu", announced.to_str()), Some(7));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn chemin_annonce_dangereux_ignore() {
        let root = temp("code-refuse");
        fs::write(root.join(format!("{RETURN_CODE_PREFIX}uuid-jeu")), b"5\n").unwrap();
        for raw in [
            "relatif/return-code-uuid-jeu",
            "/tmp/../etc/return-code-uuid-jeu",
            "/tmp/return-code-autre-uuid",
            "/tmp/return-code-uuid-jeu/..",
            "",
        ] {
            let paths = return_code_paths(&root, "uuid-jeu", Some(raw));
            assert!(
                paths.iter().all(|p| !p.to_string_lossy().contains("..")),
                "{raw:?} refusé"
            );
            assert_eq!(paths[0], root.join(format!("{RETURN_CODE_PREFIX}uuid-jeu")));
            assert_eq!(exit_code(&root, "uuid-jeu", Some(raw)), Some(5));
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn variable_de_code_de_retour_lue_sur_le_processus_ancre() {
        let root = temp("code-env");
        let announced = format!("/run/lutris/{RETURN_CODE_PREFIX}uuid-jeu");
        write_proc(&root, 10, 1, 1000, &["/usr/bin/lutris"], &[]);
        write_proc(
            &root,
            11,
            10,
            1000,
            &["/usr/bin/wine"],
            &[
                (UUID_ENV, "uuid-jeu"),
                (RETURN_CODE_ENV, announced.as_str()),
            ],
        );
        write_proc(
            &root,
            12,
            10,
            1000,
            &["/usr/bin/autre"],
            &[(UUID_ENV, "uuid-autre")],
        );
        let table = ProcTable::at(&root);
        assert_eq!(
            table.anchor_with_env(10, 1000, RETURN_CODE_ENV),
            Some(("uuid-jeu".to_owned(), Some(announced.clone())))
        );
        assert_eq!(table.env_var_of(10, RETURN_CODE_ENV), None);
        assert_eq!(
            table.anchor_with_env(12, 1000, RETURN_CODE_ENV),
            Some(("uuid-autre".to_owned(), None))
        );
        assert_eq!(table.anchor_with_env(99, 1000, RETURN_CODE_ENV), None);
        let _ = fs::remove_dir_all(&root);
    }

    /// Vrai si `candidate` est la racine ou l'un de ses descendants d'après les `PPid` de `/proc`.
    /// La remontée s'arrête sur un cycle pour ne jamais boucler sur une lecture incohérente.
    fn is_self_or_descendant(table: &ProcTable, root: u32, candidate: u32) -> bool {
        let mut current = Some(candidate);
        let mut seen = BTreeSet::new();
        while let Some(pid) = current {
            if pid == root {
                return true;
            }
            if !seen.insert(pid) {
                return false;
            }
            current = table.info(pid).and_then(|info| info.parent);
        }
        false
    }

    /// Vérification sur le vrai `/proc` : un processus enfant porteur de l'ancre est retrouvé.
    ///
    /// Le shell est forcé de créer un fils (`sleep 30 & wait`) : le test ne dépend ainsi pas de
    /// l'optimisation `exec` propre à tel ou tel `/bin/sh`. Ce fils hérite de l'ancre, exactement
    /// comme la commande de jeu lancée par Lutris.
    #[test]
    fn ancres_reelles_sur_proc() {
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};
        use std::thread;
        use std::time::{Duration, Instant};

        let table = ProcTable::system();
        let me = std::process::id();
        let uid = table.uid_of(me).expect("uid du processus courant lisible");
        let uuid = format!("zos-test-{me}-{me}");
        let mut child = Command::new("/bin/sh")
            .arg("-c")
            .arg("sleep 30 & wait")
            .env(UUID_ENV, &uuid)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("lancement de la sonde");
        let pid = child.id();

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut found = Vec::new();
        let mut inherited = false;
        while Instant::now() < deadline {
            found = table.pids_with_uuid(&uuid, uid);
            inherited = found
                .iter()
                .any(|p| *p != pid && is_self_or_descendant(&table, pid, *p));
            if found.contains(&pid) && inherited {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        // L'ancre est réellement lue dans /proc sur notre enfant...
        assert!(
            found.contains(&pid),
            "l'ancre doit être lue dans /proc : {found:?}"
        );
        // ... et seulement sur notre enfant ou sa descendance : aucun processus étranger, même
        // avec le même uid, ne doit porter cette ancre. L'assertion d'origine attendait un seul
        // PID, ce qui supposait que /bin/sh fasse un `exec` au lieu de forker un fils héritier.
        assert!(
            found.iter().all(|p| is_self_or_descendant(&table, pid, *p)),
            "ancre portée par un processus étranger : {found:?}"
        );
        assert_eq!(table.uuid_in_tree(me, uid).as_deref(), Some(uuid.as_str()));
        assert_eq!(table.uuid_in_tree(pid, uid).as_deref(), Some(uuid.as_str()));

        // Le fils hérite de l'ancre : la détection doit le voir, lui aussi.
        assert!(inherited, "le processus enfant doit hériter de l'ancre");
        let descendants: Vec<u32> = table
            .processes()
            .into_iter()
            .filter(|info| info.uid == uid && info.parent == Some(pid))
            .map(|info| info.pid)
            .collect();
        assert!(!descendants.is_empty(), "le shell sonde doit avoir un fils");
        for descendant in &descendants {
            assert!(
                found.contains(descendant),
                "le fils hérite de l'ancre et doit être détecté : {descendant}"
            );
        }
        // Détection d'instance : notre sonde doit être vue comme une instance `/bin/sh`, et
        // l'exclusion de ses PID doit la faire disparaître. Les autres tests du binaire lancent
        // aussi des scripts `/bin/sh` : l'assertion globale d'absence d'instance dépendait de
        // l'ordre d'exécution des tests, pas d'une propriété du code. On borne donc le contrôle
        // à notre propre descendance, ce qui vérifie détection et exclusion sans faux positif.
        let seen = table.instances(Path::new("/bin/sh"), uid, &[]);
        assert!(
            seen.contains(&pid),
            "notre sonde doit être détectée comme instance : {seen:?}"
        );
        let ours: Vec<u32> = seen
            .iter()
            .copied()
            .filter(|p| is_self_or_descendant(&table, pid, *p))
            .collect();
        assert_eq!(
            ours,
            vec![pid],
            "un seul shell dans notre descendance : {ours:?}"
        );
        let remaining = table.instances(Path::new("/bin/sh"), uid, &found);
        assert!(
            remaining
                .iter()
                .all(|p| !is_self_or_descendant(&table, pid, *p)),
            "la sonde doit être exclue des instances : {remaining:?}"
        );

        // Le descendant hérite de l'ancre : le groupe entier est arrêté.
        let _ = nix::sys::signal::killpg(
            nix::unistd::Pid::from_raw(pid as i32),
            nix::sys::signal::Signal::SIGKILL,
        );
        let _ = child.kill();
        let _ = child.wait();
        // Après la fin du processus, l'ancre ne doit plus être trouvée.
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && !table.pids_with_uuid(&uuid, uid).is_empty() {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(table.pids_with_uuid(&uuid, uid).is_empty());
    }
}
