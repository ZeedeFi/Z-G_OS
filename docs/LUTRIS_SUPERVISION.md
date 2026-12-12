# Supervision du vrai processus d'un jeu Lutris

Statut : **implémenté en v0.5.0**, testé avec des scripts factices et de vrais processus ; **non vérifié sur une
installation Lutris réelle** (Lutris est absent de l'environnement de développement, comme exigé).

Sources lues : dépôt officiel `lutris/lutris`, étiquette **v0.5.14** (la seule version acceptée par la détection),
fichiers `lutris/game.py`, `lutris/command.py`, `lutris/gui/application.py` et `lutris/runners/wine.py`.
Les numéros de ligne cités sont ceux de cette étiquette.

## 1. Ce que fait Lutris au lancement

1. `lutris lutris:rungameid/<id>` démarre l'application Gtk (`application_id = "net.lutris.Lutris"`,
   `Gio.ApplicationFlags.HANDLES_COMMAND_LINE`, `gui/application.py:67-68`).
2. `do_command_line` retrouve le jeu par `games.id`, crée `Game(id)` et appelle `game.launch(...)`
   (`gui/application.py:676-695`). Sans fenêtre visible, l'application se termine quand le jeu s'arrête.
3. `Game.start_game` crée un `MonitoredCommand` sur les arguments du runner et le démarre
   (`game.py:705-736`). Le processus lancé est le script `share/lutris/bin/lutris-wrapper`
   (`command.py:19-35`), via `subprocess.Popen` (`command.py:229-236`).
4. `MonitoredCommand.get_environment` ajoute `LUTRIS_GAME_UUID` (uuid4) à l'environnement de l'enfant
   (`command.py:121-131`). Tous les descendants du jeu héritent de cette variable.
5. Le wrapper écrit le code de retour dans `/tmp/lutris-<uuid>` (`command.py:174-186`), et Lutris
   écrit le nom du jeu dans `$CACHE/lutris/now-playing.txt` (`game.py:45`, `:734`).
6. Pour arrêter un jeu, Lutris énumère les PID dont l'environnement contient `LUTRIS_GAME_UUID == game_uuid`,
   plus ceux dont la ligne de commande contient le dossier du jeu ou `pressure-vessel`
   (`game.py:789-810`).

**Lu dans le code :** aucun `setsid`, aucun `start_new_session`, aucun double fork. Le wrapper reste dans le
groupe de processus de Lutris. Lutris ne se détache donc pas volontairement de l'arbre de processus.

> **Note 0.5.23** : la version 0.5.23 écrit le code de retour dans le fichier annoncé par la variable
> `LUTRIS_RETURN_CODE_FILE` (`$TMPDIR/return-code-<uuid>`). Depuis l'étape 1 de l'audit, Z-OS_API lit
> ce chemin en priorité, puis `<temp>/return-code-<uuid>`, puis `/tmp/lutris-<uuid>` (repli 0.5.14).
> Le reste de ce document décrit la 0.5.14 et n'est pas modifié.

## 2. Le cas qui casse une supervision par PID direct

L'application est une application Gtk à instance unique : elle s'enregistre sur le bus de session sous
`net.lutris.Lutris`. Comportement standard de `GApplication` : si une instance tourne déjà, la nouvelle
commande est transmise à l'instance existante, puis le second processus se termine.

Conséquence : le processus `lutris` lancé peut mourir en quelques centaines de millisecondes, alors que le jeu
tourne dans l'instance déjà ouverte. Un superviseur qui suit seulement le PID enfant signale `exited` à tort.

**Déduit du code, non vérifié ici :** ce comportement dépend d'un bus de session et d'une instance Lutris
existante. Les deux sont absents de l'environnement de développement.

Second cas, plus simple : sans serveur graphique, Lutris ne peut pas lancer un jeu du tout. Le processus échoue
immédiatement ; le superviseur le signale correctement comme `exited` avec un code non nul.

## 3. Options examinées

| Option | Principe | Avantages | Défauts |
|---|---|---|---|
| A. Suivi du PID direct | Suivre le PID enfant | Simple, sûr | Faux « terminé » si Lutris transmet la commande à une instance existante |
| B. Refus si une instance tourne | Détecter une instance avant de lancer | Le PID enfant est le propriétaire réel ; aucune adoption | Refuse un usage courant (Lutris déjà ouvert) |
| C. Ancre `LUTRIS_GAME_UUID` | Suivre tous les processus de même uid portant cet uuid | Suit le vrai jeu, même détaché ; arrêt du vrai jeu | Lecture de `/proc/*/environ` ; coût d'énumération ; code de sortie via `/tmp/lutris-<uuid>` |
| D. Interface officielle | D-Bus ou CLI de contrôle | Propre | **N'existe pas** en 0.5.14 : aucun point d'entrée pour interroger ou arrêter un jeu |

Option D rejetée : aucune API de ce type dans le code lu. La v0.5.0 applique **B et C ensemble** : B pour écarter
l'ambiguïté, C pour suivre le jeu quand il se détache du processus lancé.

## 4. Conception implémentée (v0.5.0)

1. **Refus d'ambiguïté** — `ProcTable::instances` cherche dans `/proc` un processus du même uid dont les deux
   premiers arguments désignent le binaire validé, hors Z-OS_API. S'il en existe un : `BackendError::Refused`
   avec le PID. Aucun lancement ambigu.
2. **Groupe de processus propre** — `Command::process_group(0)` : Z-OS_API possède le groupe de l'enfant.
3. **Ancre** — pendant le démarrage, `LutrisProcess::try_wait` lit la descendance de l'enfant (par `PPid`) toutes
   les 200 ms, et plus vite après la fin de l'enfant (grâce de 500 ms). La première ancre bien formée est retenue :
   alphanumériques et `-`, 64 caractères au plus. Une valeur hostile ne peut pas devenir un nom de fichier.
4. **État réel** — `running` tant qu'un processus du même uid porte l'ancre ; `exited` quand il n'en reste aucun.
5. **Code de sortie** — lu une fois dans `<tmpdir>/lutris-<uuid>`. Le fichier est effacé par Lutris lui-même :
   absent = code inconnu (`null`), jamais une valeur inventée.
6. **Arrêt** — SIGTERM au groupe et à chaque porteur de l'ancre, puis SIGKILL après 5 s. Aucun processus sans
   cette ancre n'est signalé.
7. **Lecture seule** — `/proc` est lu, jamais écrit ; `/tmp/lutris-<uuid>` n'est ni modifié ni supprimé.
8. **Repli documenté** — si aucune ancre n'apparaît avant la fin du processus lancé, la supervision retombe sur le
   PID enfant. Ce cas signifie que Lutris n'a pas créé de commande de jeu.

## 5. Limites à conserver dans la documentation

- L'environnement d'un processus n'est lisible que par son propriétaire : l'ancre ne fonctionne que si Lutris
  tourne sous le même uid que Z-OS_API (c'est le cas prévu).
- Un jeu lancé sans passer par Lutris n'a pas d'uuid : il reste hors de portée.
- Un redémarrage de Z-OS_API perd l'ancre. Aucun processus n'est adopté au démarrage.
- Un jeu démarré alors qu'aucune instance Lutris ne tournait, mais dont l'ancre apparaît après la fin du processus
  lancé, est signalé `exited` : le repli ne devine pas de PID.
- L'analyse de ce document porte sur la version 0.5.14. La 0.5.23 est acceptée depuis l'étape 2 et son code de
  retour est lu (voir la note de la section 1) ; le reste de son comportement de lancement n'a pas été relu.
- Aucun test réel n'est possible ici : ni Lutris, ni bus de session, ni affichage.

## 6. Ce qui reste à vérifier sur une vraie machine

1. L'ordre réel des événements : `lutris` vivant pendant le jeu, ancre visible dans `/proc`.
2. Le refus d'instance quand Lutris est déjà ouvert, et son absence quand il est fermé.
3. Le code de sortie réel de `/tmp/lutris-<uuid>` (signe, valeur pour un arrêt par signal).
4. Le comportement avec Wine/Proton et `pressure-vessel` (descendants qui changent d'arbre).
