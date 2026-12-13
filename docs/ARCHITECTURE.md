# Z-OS_API : architecture (v0.5.2)

Ce document décrit l'architecture **implémentée**. Les éléments non réalisés sont marqués « prévu ».

## 1. Vue d'ensemble

```
 Client (zos-api request, futurs Z-UI_*)
      │  socket Unix SOCK_STREAM, trames u32 big-endian
      ▼
 ┌────────────────────────────────────────────────────────────────┐
 │ zos-transport::server : limite de connexions (C_BUSY),         │
 │   SO_PEERCRED -> niveau, handshake v2 sous délai,              │
 │   trames chiffrées, inactivité et durée de session bornées     │
 ├────────────────────────────────────────────────────────────────┤
 │ zos-dispatch::Dispatcher : version, horodatage, anti-rejeu,    │
 │   opération connue, niveau, validation du schéma               │
 ├────────────────────────────────────────────────────────────────┤
 │ zos-modules : Ping, SystemSnapshot, ProcessList, StorageList,  │
 │   GameHandler x11 (traduction des erreurs en codes ACS)        │
 ├────────────────────────────────────────────────────────────────┤
 │ zos-games : GameManager, machine d'états, bibliothèque,        │
 │   backends (native, lutris), supervision des processus         │
 └────────────────────────────────────────────────────────────────┘
 Transverse : zos-acs (protocole, registre généré, schémas), zos-crypto (trousseau, handshake, canal),
              zos-security (niveaux, anti-rejeu, horodatage), zos-core (utilitaires).
```

## 2. Crates

| Crate | Rôle | État |
|---|---|---|
| zos-core | Validation d'identifiant ACS | Fait, testé |
| zos-acs | Protocole v2, registre généré, codes, schémas | Fait, testé |
| zos-crypto | Trousseau PSK, handshake v2, canal ChaCha20-Poly1305 | Fait, testé |
| zos-security | Niveaux d'accès, anti-rejeu, horodatage | Fait, testé |
| zos-dispatch | Routage, contrôle, validation, traitement des trames | Fait, testé |
| zos-transport | Socket Unix, framing, limites, délais, serveur, client | Fait, testé sur sockets réels |
| zos-games | GameManager, backend natif, supervision (`session`, `supervisor`), sans dépendance au protocole ni à Lutris | Fait, testé |
| zos-lutris | Détection de l'installation Lutris, lecture seule de `pga.db`, construction de la commande de lancement, suivi par ancre `LUTRIS_GAME_UUID` (`procs`, `process`) | Fait, testé synthétiquement et sur `/proc` réel ; comportement Lutris réel non vérifié |
| zos-modules | Modules métier exposés en ACS | 4 modules, GameManager et 3 opérations de processus ; 8 autres domaines prévus |
| zos-api (racine) | Binaire : `serve`, `request`, `keys` | Fait, testé manuellement |
| zos-priv | Processus d'aide privilégié | Conception seulement (`docs/PRIVILEGES.md`) |

## 3. Décisions

| Sujet | Décision | Motif |
|---|---|---|
| Socket | SOCK_STREAM, trames u32 big-endian, 64 KiB max | Simple, portable, compatible tokio |
| Chemins | `$XDG_RUNTIME_DIR/zos-api/api.sock` (0600 dans 0700) ; `$XDG_CONFIG_HOME/zos-api/keyring.json` (0600) ; `$XDG_DATA_HOME/zos-api/` (0700) | Accès limité au propriétaire |
| Appelant | SO_PEERCRED : uid du serveur → User ; root → Privileged ; autres refusés | Identité fournie par le noyau |
| Authentification | Trousseau PSK identifié, HMAC-SHA256 mutuel sur la transcription | Prouve la possession de la clé sans la transmettre |
| Confidentialité | X25519 éphémère, HKDF, ChaCha20-Poly1305 | Confidentialité persistante ; primitives maintenues |
| Anti-rejeu | Compteur de transport, fenêtre ACS de 64, horodatage ±30 s | Trois couches indépendantes |
| Limites | 64 connexions, handshake 10 s, inactivité 300 s, session 3600 s | Valeurs prudentes, configurables dans `Limits` |
| Révocation | Trousseau relu à chaque handshake | Effet sans redémarrage ; sessions existantes bornées par `max_session` |
| Validation | Schéma par opération ; champs inconnus refusés | Pas d'entrée non déclarée jusqu'aux modules |
| Concurrence | Tokio pour les I/O ; traitement dans `spawn_blocking` | Une requête lente ne bloque pas le runtime |
| SystemMonitor | Thread d'échantillonnage à 1 Hz, instantané partagé | Pas d'attente par requête |
| ProcessList | Cache TTL de 2 s | Évite de relire tous les processus à chaque requête |
| Registre | Source unique `acs/registry.tsv` ; code et documentation générés | Pas de divergence |
| Bibliothèque de jeux | JSON 0600, écriture atomique, verrou unique | Simple ; suffisant pour un usage personnel |
| Backends | Trait `GameBackend` ; le gestionnaire ne connaît que le trait | Ajout de backend sans modifier `GameManager` |
| Journal | `tracing` sur stderr, sans secret | Diagnostic sans fuite |

## 4. Protocole de session (v2)

1. Client → serveur : `OP_HANDSHAKE_HELLO` {F_KEYID, F_PUBKEY, F_NONCE}.
2. Serveur → client : réponse {F_PUBKEY, F_NONCE, F_MAC = HMAC(clé, "server" || T)},
   où T = SHA-256(domaine v2 || |K| || K || Ec || Nc || Es || Ns).
3. Client : vérifie F_MAC, calcule le secret, envoie `OP_HANDSHAKE_AUTH` {F_MAC = HMAC(clé, "client" || T)}.
4. Serveur : vérifie, dérive les clés de session (HKDF, sel = T), répond OK.
5. Trames : ChaCha20-Poly1305, AAD fixe, nonce = 4 zéros + compteur 64 bits par sens.

## 5. Opérations ACS

| Domaine | Opérations | Niveau |
|---|---|---|
| Système | PING, SYSTEM_SNAPSHOT, PROCESS_LIST, STORAGE_LIST | Public / User |
| Transport | HANDSHAKE_HELLO, HANDSHAKE_AUTH | Transport |
| Jeux | GAME_ADD, GAME_REMOVE, GAME_GET, GAME_LIST, GAME_PREPARE, GAME_VERIFY, GAME_UNINSTALL | User |
| Statistiques | GAME_STATS (lecture seule des métadonnées durables) | User |
| Processus de jeu | GAME_LAUNCH, GAME_RUN_STATUS, GAME_STOP | User |
| Lutris | LUTRIS_STATUS, LUTRIS_GAMES (lecture seule de `pga.db`) | User |

Codes de réponse : voir `acs/REGISTRY.md` (généré).

### Statistiques d'un jeu

Deux chemins, une seule source : les champs `stats` du registre JSON des jeux. Aucune donnée n'est recalculée ni
dupliquée.

- `OP_GAME_STATS` (`FR9RHYL6`, niveau User, champ requis `F_GAME_ID`) renvoie uniquement les statistiques.
- `GAME_GET` et `GAME_LIST` renvoient les mêmes champs avec les mêmes identifiants, en plus des informations du jeu.

| Champ ACS | Contenu |
|---|---|
| `F_PLAYTIME_SECS` | Temps de jeu cumulé, sessions comptabilisées (secondes) |
| `F_SESSIONS` | Nombre de sessions comptabilisées |
| `F_LAST_LAUNCH_AT` | Date du dernier lancement (secondes Unix), absente si inconnue |
| `F_LAST_END_AT` | Date de la dernière fin de session, absente si inconnue |
| `F_EXIT_CODE` | Code de sortie de la dernière session, absent si inconnu |

Une valeur jamais mesurée est **absente** : aucune date ni aucun code n'est inventé. Un jeu inconnu donne
`C_NOT_FOUND`. Les ajouts sont additifs : protocole ACS toujours en version 2, aucun identifiant existant modifié.

## 6. Machine d'états d'un jeu

```
 registered --prepare--> prepared --verify (contenu présent)--> installed
      ^                    |  ^                                    |
      |                    |  └────── verify (contenu absent) ─────┘ -> failed
      +------uninstall-----+---------------- uninstall --------------+
 failed --prepare--> prepared        failed --uninstall--> registered
 registered --verify (lecture seule)--> installed | failed
 remove : seulement depuis registered ou failed
```

`verify` est accepté depuis `registered` : un jeu installé par un outil externe (Lutris) n'est pas préparé par
Z-OS_API. L'opération ne fait que lire l'état réel ; elle ne crée ni ne supprime aucun fichier.
Un jeu lancé n'est pas un nouvel état de la bibliothèque : l'état du processus est tenu à part (§10).

## 7. Modules : état

| Domaine | État |
|---|---|
| Ping, SystemSnapshot | Fait |
| ProcessList | Fait (lecture, cache) ; pas de contrôle de processus |
| StorageList | Fait (lecture seule, filtrée) |
| GameManager natif | Fait |
| Registre JSON des jeux (v3) : migration, validation, métadonnées durables | Fait dans `zos-games` (`library`, `model`) |
| GameManager Lutris | Détection, découverte, vérification et lancement ; préparation et désinstallation `NotImplemented` |
| Supervision des processus (lancement, état, arrêt) | Fait dans `zos-games` (`supervisor`) ; suivi Lutris par ancre dans `zos-lutris` (`process`) ; pas de module LaunchManager séparé |
| GameMetadata | Prévu |
| ControllerManager, NetworkManager, BluetoothManager, AudioManager | Prévu |
| UpdateManager, AccountManager | Prévu |

## 8. Écarts par rapport à la v0.3

- Protocole ACS v2 et registre v5 (incompatibilités documentées dans `CHANGELOG.md`).
- `--keyfile` remplacé par `--keyring`.
- `default_dispatcher` prend une configuration de données.

## 8bis. Registre JSON des jeux (v0.5.1)

Le fichier de bibliothèque (`library.json`, 0600) est le **registre des jeux**. Le **registre des opérations ACS**
(`acs/registry.tsv`) reste un document séparé du protocole réseau ; le marqueur `"kind": "z-games-library"`
interdit de lire l'un pour l'autre. Le format complet est décrit dans `docs/REGISTRE_JSON.md`.

- Version courante 3 : `stats` par jeu (temps de jeu, sessions, dernière session, code de sortie), en plus de
  `revision` (v2) et des champs de base (v1).
- Migration au démarrage : un fichier v1 ou v2 est lu, migré en mémoire et réécrit en v3 par la première écriture
  réussie. Un échec d'écriture n'empêche pas l'ouverture ; les données restent migrées en mémoire.
- Validation stricte à la lecture et à l'écriture (`Game::validate`). Un fichier invalide est refusé, jamais réécrit.
- Comptabilisation : `launch` enregistre la session, `run_status` et `stop` enregistrent la fin au premier constat,
  une seule fois par lancement. Aucune valeur n'est inventée.
- Les métadonnées sont persistées et exposées en lecture par `OP_GAME_STATS`, `GAME_GET` et `GAME_LIST` (v0.5.2).

## 8quater. GameManager : cycle d'une opération (étape 2)

1. Réservation du jeu (marqueur d'opération) et lecture d'un instantané, verrou très court.
2. Réconciliation si l'état est transitoire, à partir de l'état réel des fichiers.
3. Intention persistée (`Preparing` / `Uninstalling`), puis appel backend SANS verrou, puis résultat persisté.
4. La mémoire n'est mise à jour qu'après persistance réussie. Le stockage est une abstraction interne `LibraryStorage`.

Ce n'est pas une boutique : Z-G OS n'achète ni ne télécharge de jeux.

## 9. Intégration Lutris : détection et découverte

La détection et la découverte de `zos-lutris` n'exécutent jamais Lutris et n'écrivent rien : elles déterminent si
une installation de paquet système officiel est présente, puis lisent les jeux dans `pga.db` en lecture seule.
Le lancement (§9, `launcher.rs`) est le seul point qui exécute le binaire `lutris`, et seulement pour un jeu
installé, avec `lutris:rungameid/<id>`.

Chaîne de décision (ordre fixe) :
1. Recherche de l'exécutable `lutris` dans le PATH (entrées absolues seulement), puis dans les
   répertoires système `/usr/local/bin`, `/usr/bin`, `/usr/games`, `/snap/bin` ; absent -> `NotInstalled`.
2. Résolution du chemin réel ; lien cassé -> `NotInstalled`.
3. Chemin Flatpak ou Snap -> `UnsupportedInstallType` (aucune requête de paquet).
4. Distribution (`ID` puis `ID_LIKE` de `/etc/os-release`) : `debian`, `ubuntu` (dpkg), `arch` (pacman), `fedora` (rpm). Un dérivé est accepté seulement si `ID_LIKE` contient `debian` ou `ubuntu` ; autre -> `UnsupportedInstallType { UnknownDistribution }`.
5. Propriétaire du fichier selon le gestionnaire : absent, non possédé, requête en échec -> `UnsupportedInstallType`.
6. Nom du paquet différent de `lutris` (ex. `lutris-git`) -> `UnsupportedPackage`.
7. Version amont hors liste validée (0.5.14 seule) -> `UnvalidatedVersion`.
8. Sinon -> `Available`.

### Découverte des jeux (`discovery.rs`)

1. Résolution de `pga.db` : `XDG_DATA_HOME/lutris/pga.db`, ou `HOME/.local/share/lutris/pga.db`, avec surcharge
   absolue lue dans `pga_path` de `~/.config/lutris/lutris.conf`. Un chemin relatif est ignoré.
2. Ouverture avec `SQLITE_OPEN_READ_ONLY` et délai d'attente de 1,5 s. Aucune instruction d'écriture n'existe.
3. Vérification de `PRAGMA table_info(games)` : colonnes requises `id`, `name`, `installed`, `configpath`.
   Les colonnes `slug`, `runner`, `platform`, `directory` sont lues si elles existent. Colonne requise absente :
   `SchemaUnknown` avec la liste des colonnes manquantes.
4. Lecture de toutes les lignes, triées par `id`. Un jeu est installé si `installed = 1` ET `configpath` non vide,
   comme `Game.is_installed` dans Lutris. Aucune ligne n'est fusionnée : deux lignes de même slug restent distinctes.

États produits : `DatabaseMissing`, `DatabaseLocked`, `SchemaUnknown { missing }`.

Opérations ACS (niveau User, sans paramètre) :

- `OP_LUTRIS_STATUS` : renvoie `C_OK` avec `F_LUTRIS_STATE`, même lorsque l'état est un refus.
- `OP_LUTRIS_GAMES` : renvoie `C_OK` avec `F_GAMES`. La découverte est refusée si l'état n'est pas `Available`
  (`C_BACKEND_ERROR`). Chaque jeu porte `F_LUTRIS_ID` (identité), `F_BACKEND_REF` (slug, affichage), `F_TITLE`,
  `F_RUNNER`, `F_INSTALLED`, `F_CONFIG_PATH` et `F_LOCATION` (dossier).

### Lancement (`launcher.rs`)

Forme unique : `lutris:rungameid/<id>`, où `<id>` est `games.id` de Lutris, stocké dans `Game.backend_ref`.
La forme `lutris:<slug>` est refusée : elle peut ouvrir une boîte de dialogue ou lancer une installation.

1. `parse_game_ref` : 1 à 18 chiffres, pas de zéro initial, pas de signe, pas d'espace. Refus sinon.
2. `run_game_uri` construit l'URI depuis l'entier validé. Aucune concaténation de texte utilisateur.
3. `check_binary` : chemin absolu, exécutable, identique au chemin validé par la détection (aucun lien non contrôlé).
4. `child_environment` : `env_clear`, PATH fixe, puis liste blanche (`HOME`, `DISPLAY`, `XDG_*`, `DBUS_*`, etc.).
   `LD_PRELOAD` et toute autre variable de l'appelant ne passent pas.
5. `Command` avec arguments séparés : aucun shell. stdin, stdout et stderr sont fermés (pas de blocage sur un tube).

## 10. Lancement et supervision d'un jeu

Chaîne : ACS -> `GameHandler` -> `GameManager::launch` -> backend -> `session::LaunchedProcess` ->
thread `supervisor` -> `RunStatus` lu par ACS.

- `launch` exige l'état `installed` (sinon `C_INVALID_STATE`) et refuse un second lancement du même jeu (`Busy`).
- Le backend Lutris refuse un jeu non installé et un état de détection autre que `Available`.
- Rien n'est écrit dans la bibliothèque : lancer ne change pas `GameState`.

Machine du processus (distincte de `GameState`) :

```
 not_running --launch--> running --stop--> stopping --> exited
      ^                      |                            |
      |                      +---- fin spontanée ---------+
      +---------------------- failed (suivi ou arrêt impossible)
```

| Élément | Valeur |
|---|---|
| Détection de fin | `try_wait` toutes les 20 ms, sans attente bloquante |
| Code de sortie | code du processus ; terminé par un signal -> 128 |
| Arrêt | SIGTERM au groupe créé au lancement et aux processus porteurs de l'ancre, puis SIGKILL après 5 s de grâce |
| Attente de `stop` | 5 s + 1 s au maximum, puis réponse |
| Arrêt sans processus | `not_running`, sans erreur (idempotent) |
| Redémarrage du serveur | les processus ne sont pas adoptés : `not_running` |

Un processus lancé avant un redémarrage continue de tourner hors de Z-OS_API. L'API ne prétend pas le suivre.

### Ancre `LUTRIS_GAME_UUID` (v0.5.0)

Lutris est une application Gtk à instance unique. Si une instance tourne déjà, notre commande est transmise par le
bus de session : le processus lancé meurt aussitôt alors que le jeu continue. Depuis 0.5.0, le backend refuse ce cas
et suit le vrai jeu par son ancre :

1. **Refus d'ambiguïté** : avant le lancement, `ProcTable::instances` cherche dans `/proc` un processus du même uid
   qui exécute le binaire validé (hors Z-OS_API). S'il en existe un, le lancement est refusé
   (`BackendError::Refused`, message avec le PID). Aucun lancement ambigu n'est tenté.
2. **Groupe propre** : l'enfant est lancé avec `process_group(0)`. Z-OS_API peut arrêter l'arbre entier sans
   toucher aux autres processus de l'utilisateur.
3. **Ancre** : Lutris pose `LUTRIS_GAME_UUID` sur la commande du jeu (`command.py:121-131`, v0.5.14). Pendant le
   démarrage, `LutrisProcess` lit la descendance de l'enfant dans `/proc` (toutes les 200 ms, plus rapidement si
   l'enfant se termine) et retient la première ancre bien formée : alphanumériques et `-`, 64 caractères au plus.
4. **État réel** : le jeu est `running` tant qu'un processus du même uid porte cette ancre, même si le processus
   lancé est déjà terminé. Sinon le jeu est terminé.
5. **Code de retour** : lu dans `<tmpdir>/lutris-<uuid>`, le fichier que Lutris écrit puis efface. Absent, illisible
   ou non numérique : code inconnu (`null`), jamais une valeur inventée.
6. **Arrêt** : SIGTERM au groupe et à chaque processus porteur de l'ancre ; SIGKILL après la grâce sur les mêmes
   cibles. Aucun processus sans cette ancre n'est signalé.
7. **Repli documenté** : si aucune ancre n'apparaît avant la fin du processus lancé, la supervision retombe sur le
   PID enfant (comportement 0.4.3). Ce cas signifie que Lutris n'a pas créé de commande de jeu.

`/proc` est seulement lu. Le mécanisme exige que Lutris tourne sous le même uid que Z-OS_API, et ne retrouve pas un
jeu lancé hors de Lutris. Analyse complète : `docs/LUTRIS_SUPERVISION.md`.
