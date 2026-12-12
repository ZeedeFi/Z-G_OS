//! Processus Lutris supervisé par son ancre `LUTRIS_GAME_UUID`.
//!
//! Lutris est une application Gtk à instance unique. Quand une instance tourne déjà, la commande
//! est transmise par le bus de session et le processus lancé par Z-OS_API se termine aussitôt,
//! alors que le jeu continue. Suivre seulement le PID enfant donnerait donc un faux « terminé ».
//!
//! Ce type corrige ce cas, sans jamais adopter un processus étranger :
//!
//! 1. l'enfant est lancé dans son propre groupe de processus (`process_group(0)`) ;
//! 2. après le lancement, la descendance de l'enfant est lue dans `/proc` pour y trouver l'ancre
//!    `LUTRIS_GAME_UUID` (posée par Lutris sur la commande du jeu) ;
//! 3. tant qu'un processus de même uid porte cette ancre, le jeu est `running` ;
//! 4. l'arrêt envoie le signal à ce groupe et à tous les processus qui portent l'ancre ;
//! 5. le code de retour est lu dans le fichier annoncé par `LUTRIS_RETURN_CODE_FILE`
//!    (`<temp>/return-code-<uuid>` en 0.5.23), puis, en repli, dans `<temp>/lutris-<uuid>`
//!    (0.5.14). Jamais inventé.
//!
//! Sans ancre (Lutris n'a pas démarré, ou a échoué avant de créer la commande du jeu), le suivi
//! retombe sur le PID enfant, comme en 0.4.3. Ce repli est documenté, pas masqué.

use std::io;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use nix::sys::signal::{kill, killpg, Signal};
use nix::unistd::Pid;
use zos_games::{LaunchedProcess, ProcessExit};

use crate::procs::{exit_code, ProcTable, RETURN_CODE_ENV};

/// Un cycle sur ce nombre de `try_wait` déclenche une lecture de `/proc`. À 20 ms par
/// interrogation, cela fait une énumération toutes les 200 ms.
pub const ANCHOR_SCAN_EVERY: u32 = 10;

/// Délai laissé à l'ancre après la fin du processus enfant, avant de conclure au repli.
pub const ANCHOR_GRACE: Duration = Duration::from_millis(500);

/// Processus d'un jeu Lutris, avec suivi par ancre.
pub struct LutrisProcess {
    child: Child,
    pid: u32,
    /// Propriétaire attendu de l'ancre. `None` si `/proc` ne le donne pas : le filtre est alors
    /// désactivé plutôt que remplacé par une valeur inventée.
    uid: Option<u32>,
    table: ProcTable,
    temp: PathBuf,
    uuid: Option<String>,
    /// Chemin de code de retour annoncé par le jeu (`LUTRIS_RETURN_CODE_FILE`), s'il est lisible.
    return_code_file: Option<String>,
    ticks: u32,
    child_exit: Option<ProcessExit>,
    child_exit_at: Option<Instant>,
    finished: Option<ProcessExit>,
}

impl LutrisProcess {
    /// Lance la commande dans son propre groupe de processus. stdin, stdout et stderr sont fermés :
    /// aucun tube ne peut bloquer le jeu.
    ///
    /// La commande est fournie par l'appelant (arguments séparés, aucun shell). Le groupe est
    /// créé ici : Z-OS_API peut ainsi arrêter l'arbre entier sans toucher aux autres processus.
    pub fn spawn(mut command: Command, table: ProcTable, temp: PathBuf) -> io::Result<Self> {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let child = command.spawn()?;
        let pid = child.id();
        let uid = table.uid_of(std::process::id());
        Ok(Self {
            child,
            pid,
            uid,
            table,
            temp,
            uuid: None,
            return_code_file: None,
            ticks: 0,
            child_exit: None,
            child_exit_at: None,
            finished: None,
        })
    }

    /// Ancre trouvée, si elle l'est déjà.
    pub fn anchor(&self) -> Option<&str> {
        self.uuid.as_deref()
    }

    fn resolve_anchor(&mut self) {
        if self.uuid.is_some() {
            return;
        }
        let Some(uid) = self.uid else {
            return;
        };
        if let Some((uuid, return_code_file)) =
            self.table.anchor_with_env(self.pid, uid, RETURN_CODE_ENV)
        {
            self.uuid = Some(uuid);
            self.return_code_file = return_code_file;
        }
    }

    /// Vrai si au moins un processus porte encore l'ancre.
    fn anchor_alive(&self, uuid: &str) -> bool {
        self.uid
            .map(|uid| self.table.first_with_uuid(uuid, uid).is_some())
            .unwrap_or(false)
    }

    fn signal_group(&self, sig: Signal) -> io::Result<()> {
        let mut first_error = None;
        if let (Some(uuid), Some(uid)) = (self.uuid.as_deref(), self.uid) {
            for pid in self.table.pids_with_uuid(uuid, uid) {
                if let Err(e) = kill(Pid::from_raw(pid as i32), sig) {
                    if e != nix::errno::Errno::ESRCH {
                        first_error.get_or_insert(e);
                    }
                }
            }
        }
        // Le groupe créé au lancement couvre le wrapper et, par héritage, le jeu.
        if let Err(e) = killpg(Pid::from_raw(self.pid as i32), sig) {
            if e != nix::errno::Errno::ESRCH {
                first_error.get_or_insert(e);
            }
        }
        match first_error {
            Some(e) => Err(io::Error::other(e.to_string())),
            None => Ok(()),
        }
    }
}

impl LaunchedProcess for LutrisProcess {
    fn pid(&self) -> u32 {
        self.pid
    }

    fn try_wait(&mut self) -> io::Result<Option<ProcessExit>> {
        if let Some(exit) = self.finished {
            return Ok(Some(exit));
        }
        if self.child_exit.is_none() {
            if let Some(status) = self.child.try_wait()? {
                self.child_exit = Some(ProcessExit {
                    code: status.code().or_else(|| status.signal().map(|_| 128)),
                });
                self.child_exit_at = Some(Instant::now());
            }
        }

        self.ticks = self.ticks.wrapping_add(1);
        if self.uuid.is_none() {
            let periodic = self.ticks == 1 || self.ticks % ANCHOR_SCAN_EVERY == 0;
            let after_child = self.child_exit.is_some()
                && self
                    .child_exit_at
                    .map(|t| t.elapsed() < ANCHOR_GRACE)
                    .unwrap_or(false);
            if periodic || after_child {
                self.resolve_anchor();
            }
        }

        match self.uuid.clone() {
            Some(uuid) => {
                if self.anchor_alive(&uuid) {
                    return Ok(None);
                }
                // Le jeu est terminé : Lutris a effacé le fichier de code de retour s'il l'a lu.
                let code = exit_code(&self.temp, &uuid, self.return_code_file.as_deref())
                    .or_else(|| self.child_exit.and_then(|e| e.code));
                let exit = ProcessExit { code };
                self.finished = Some(exit);
                Ok(Some(exit))
            }
            None => {
                if let Some(exit) = self.child_exit {
                    // Lutris n'a jamais créé de commande de jeu : le lancement lui-même est fini.
                    let grace = self
                        .child_exit_at
                        .map(|t| t.elapsed() >= ANCHOR_GRACE)
                        .unwrap_or(true);
                    if grace {
                        self.finished = Some(exit);
                        return Ok(Some(exit));
                    }
                    return Ok(None);
                }
                Ok(None)
            }
        }
    }

    fn terminate(&mut self) -> io::Result<()> {
        self.signal_group(Signal::SIGTERM)
    }

    fn kill(&mut self) -> io::Result<()> {
        let _ = self.signal_group(Signal::SIGKILL);
        // `Child::kill` couvre le cas d'un enfant déjà terminé (ESRCH y est toléré par le code).
        let result = self.child.kill();
        match result {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::InvalidInput => Ok(()),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Instant;

    fn temp(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("zos-lutris-proc-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).unwrap();
        p
    }

    fn script(dir: &std::path::Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn wait<F: FnMut() -> bool>(mut f: F) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if f() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn uid() -> u32 {
        ProcTable::system()
            .uid_of(std::process::id())
            .expect("uid lisible")
    }

    #[test]
    fn processus_sans_ancre_suit_l_enfant() {
        let dir = temp("sans-ancre");
        let exe = script(&dir, "lutris", "exit 0");
        let mut cmd = Command::new(&exe);
        cmd.arg("lutris:rungameid/42");
        let mut p = LutrisProcess::spawn(cmd, ProcTable::system(), dir.clone()).unwrap();
        assert!(p.pid() > 0);
        assert_eq!(p.anchor(), None);
        assert!(wait(|| p.try_wait().unwrap().is_some()));
        let exit = p.try_wait().unwrap().unwrap();
        assert_eq!(exit.code, Some(0));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn code_de_retour_non_nul_transmis() {
        let dir = temp("code-3");
        let exe = script(&dir, "lutris", "exit 3");
        let mut p =
            LutrisProcess::spawn(Command::new(&exe), ProcTable::system(), dir.clone()).unwrap();
        assert!(wait(|| p.try_wait().unwrap().is_some()));
        assert_eq!(p.try_wait().unwrap().unwrap().code, Some(3));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn arret_du_groupe_arrete_l_enfant() {
        let dir = temp("arret");
        let exe = script(&dir, "lutris", "sleep 30");
        let mut p =
            LutrisProcess::spawn(Command::new(&exe), ProcTable::system(), dir.clone()).unwrap();
        assert!(p.try_wait().unwrap().is_none());
        p.terminate().unwrap();
        assert!(
            wait(|| p.try_wait().unwrap().is_some()),
            "SIGTERM doit arrêter le groupe"
        );
        let exit = p.try_wait().unwrap().unwrap();
        assert!(exit.code.is_none() || exit.code == Some(128), "{exit:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Cas cible : le processus lancé meurt vite, le jeu (porteur de l'ancre) continue.
    #[test]
    fn ancre_survit_a_la_fin_du_processus_lance() {
        let dir = temp("ancre");
        let uuid = format!("ancre-{}-{}", std::process::id(), uid());
        // Le processus lancé (comme Lutris) ne porte pas l'ancre : seul son descendant la porte.
        // Le jeu porte l'ancre, le lanceur reste vivant le temps du démarrage, puis se termine.
        let body = format!(
            "env {}={} sleep 30 &\nsleep 0.3\nexit 0",
            crate::procs::UUID_ENV,
            uuid
        );
        let exe = script(&dir, "lutris", &body);
        let cmd = Command::new(&exe);
        let mut p = LutrisProcess::spawn(cmd, ProcTable::system(), dir.clone()).unwrap();

        // L'enfant se termine, mais le jeu tourne encore : l'état doit rester « en cours ».
        // L'ancre est résolue pendant `try_wait` : la boucle interroge les deux.
        assert!(
            wait(|| {
                let _ = p.try_wait().unwrap();
                p.anchor().is_some()
            }),
            "ancre non trouvée"
        );
        assert_eq!(p.anchor(), Some(uuid.as_str()));
        for _ in 0..10 {
            assert!(
                p.try_wait().unwrap().is_none(),
                "le jeu tourne encore : pas de fin"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            !ProcTable::system().pids_with_uuid(&uuid, uid()).is_empty(),
            "le jeu doit être vivant"
        );

        // Arrêt : le jeu est signalé par son ancre.
        p.terminate().unwrap();
        assert!(wait(|| p.try_wait().unwrap().is_some()));
        assert!(wait(|| ProcTable::system()
            .pids_with_uuid(&uuid, uid())
            .is_empty()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn code_de_retour_lu_dans_le_fichier_temporaire() {
        let dir = temp("fichier-code");
        let uuid = format!("code-{}-{}", std::process::id(), uid());
        fs::write(dir.join(format!("lutris-{uuid}")), b"7\n").unwrap();
        let body = format!(
            "env {}={} sleep 30 &\nsleep 0.3\nexit 0",
            crate::procs::UUID_ENV,
            uuid
        );
        let exe = script(&dir, "lutris", &body);
        let cmd = Command::new(&exe);
        let mut p = LutrisProcess::spawn(cmd, ProcTable::system(), dir.clone()).unwrap();
        assert!(wait(|| {
            let _ = p.try_wait().unwrap();
            p.anchor().is_some()
        }));
        p.terminate().unwrap();
        assert!(wait(|| p.try_wait().unwrap().is_some()));
        assert_eq!(
            p.try_wait().unwrap().unwrap().code,
            Some(7),
            "le code vient du fichier écrit par Lutris"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn code_de_retour_au_nom_de_la_0_5_23() {
        // Nom par défaut de 0.5.23 : `<temp>/return-code-<uuid>`, sans variable annoncée.
        let dir = temp("fichier-code-0523");
        let uuid = format!("code23-{}-{}", std::process::id(), uid());
        fs::write(dir.join(format!("return-code-{uuid}")), b"9\n").unwrap();
        let body = format!(
            "env {}={} sleep 30 &\nsleep 0.3\nexit 0",
            crate::procs::UUID_ENV,
            uuid
        );
        let exe = script(&dir, "lutris", &body);
        let mut p =
            LutrisProcess::spawn(Command::new(&exe), ProcTable::system(), dir.clone()).unwrap();
        assert!(wait(|| {
            let _ = p.try_wait().unwrap();
            p.anchor().is_some()
        }));
        p.terminate().unwrap();
        assert!(wait(|| p.try_wait().unwrap().is_some()));
        assert_eq!(p.try_wait().unwrap().unwrap().code, Some(9));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn code_de_retour_au_chemin_annonce() {
        // `TMPDIR` peut différer : le chemin exact annoncé par le jeu doit gagner.
        let dir = temp("fichier-code-annonce");
        let ailleurs = dir.join("ailleurs");
        fs::create_dir_all(&ailleurs).unwrap();
        let uuid = format!("annonce-{}-{}", std::process::id(), uid());
        let annonce = ailleurs.join(format!("return-code-{uuid}"));
        fs::write(&annonce, b"11\n").unwrap();
        let body = format!(
            "env {}={} {}={} sleep 30 &\nsleep 0.3\nexit 0",
            crate::procs::UUID_ENV,
            uuid,
            crate::procs::RETURN_CODE_ENV,
            annonce.display()
        );
        let exe = script(&dir, "lutris", &body);
        let mut p =
            LutrisProcess::spawn(Command::new(&exe), ProcTable::system(), dir.clone()).unwrap();
        assert!(wait(|| {
            let _ = p.try_wait().unwrap();
            p.anchor().is_some()
        }));
        p.terminate().unwrap();
        assert!(wait(|| p.try_wait().unwrap().is_some()));
        assert_eq!(
            p.try_wait().unwrap().unwrap().code,
            Some(11),
            "le code vient du fichier annoncé, hors de notre temp_dir"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
