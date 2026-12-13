# État d'avancement

## 0.5.3 — Configuration native Lutris exposée par ACS ; Ubuntu : exécutable trouvé hors du PATH

- `cargo test --workspace --locked` : **319 tests, 0 échec, 0 ignoré** ; rustfmt conforme ; clippy
  `-D warnings` sans avertissement.
- Registre ACS version 10 : **92 identifiants**. Sept ajouts, aucun identifiant existant modifié.
- Fait et testé :

| Élément | Où | Tests |
|---|---|---|
| `OP_LUTRIS_GAME_CONFIG` : sections et clés scalaires du fichier natif | `zos-modules/src/lutris_config.rs` | lecture, clé imbriquée, jeu absent, `configpath` absent, fichier absent |
| `OP_LUTRIS_GAME_CONFIG_SET` : une clé modifiée ou supprimée | idem, `zos-lutris/src/config.rs` | autres clés conservées, valeur absente = suppression, noms refusés sans écriture |
| `OP_LUTRIS_GAME_RENAME` : `games.name` seulement | idem, `zos-lutris/src/discovery.rs` | nom écrit, `configpath` et `installed` inchangés, jeu absent refusé |
| Refus d'écriture si une instance Lutris tourne | `zos-lutris/src/config.rs` | instance factice détectée (test unitaire) |
| Écriture atomique et durable | `config.rs`, `env.rs` | `.tmp` relu puis renommé ; `fsync` avant `rename` |
| Recherche du binaire dans `/usr/local/bin`, `/usr/bin`, `/usr/games`, `/snap/bin` après le PATH | `zos-lutris/src/env.rs` | `/usr/games/lutris` trouvé avec un PATH sans `/usr/games` |
| Installation Snap trouvée hors du PATH refusée | idem, `detector.rs` | `UnsupportedInstallType { Snap }`, aucune requête de paquet |
| Dérivés d'Ubuntu et Debian acceptés par `ID_LIKE` | `zos-lutris/src/os_release.rs`, `detector.rs` | Linux Mint (ubuntu) et Kali (debian) -> `Available` ; CachyOS (`ID_LIKE=arch`) refusé, aucune requête |

- Non vérifié : aucune installation Lutris réelle n'a été touchée ; les tests utilisent une base SQLite
  synthétique et un environnement simulé. Le catalogue réel des clés de chaque onglet reste à relever
  sur une installation 0.5.23. Ubuntu 24.04 fournit `0.5.14-2` (validée) ; Ubuntu 26.04 fournit
  `0.5.22-1`, refusée par `UnvalidatedVersion`.

## 0.5.2 — Statistiques des jeux exposées par ACS (étape 6)

- `cargo test --workspace --locked` : **280 tests passés, 0 échec, 0 ignoré** ; rustfmt conforme ; clippy
  `-D warnings` sans avertissement.
- Registre ACS version 9 : **85 identifiants**. Cinq ajouts, aucun identifiant existant modifié
  (`OP_GAME_STATS` `FR9RHYL6`, `F_PLAYTIME_SECS`, `F_SESSIONS`, `F_LAST_LAUNCH_AT`, `F_LAST_END_AT`).
- Fait et testé :

| Élément | Où | Tests |
|---|---|---|
| `OP_GAME_STATS` : niveau User, schéma `{F_GAME_ID}`, retour des cinq champs | `zos-modules/src/games.rs` | schéma, rendu, jeu absent |
| Informations complètes : `GAME_GET` et `GAME_LIST` portent les mêmes champs, mêmes identifiants | idem | les champs de `GAME_STATS` se retrouvent à l'identique dans `GAME_GET` |
| Lecture sans appel backend, sans attente | `zos-games/src/manager.rs` (`GameManager::stats`) | jeu présent, jeu absent (`C_NOT_FOUND`) |
| Jeu sans statistiques | `tests/games_acs.rs` | zéros, dates et code de sortie absents |
| Jeu avec plusieurs sessions | idem | valeurs du fichier rendues telles quelles |
| Demande invalide (champ requis absent, champ inconnu, identifiant trop long, charge utile non objet) | idem | `C_BAD_REQUEST` |
| Persistance et relecture après redémarrage | idem, `tests/common/mod.rs` | fichier v3 relu par un second serveur |

- Non vérifié : aucune installation Lutris réelle n'a été touchée. Les tests utilisent des répertoires temporaires,
  des fichiers synthétiques et des backends factices.

## 0.5.1 — Registre JSON durable des jeux (étape 5)

- `cargo test --workspace --locked` : **273 tests passés, 0 échec, 0 ignoré** ; rustfmt conforme ; clippy
  `-D warnings` sans avertissement.
- Fait et testé :

| Élément | Où | Tests |
|---|---|---|
| Format de fichier v3, marqueur `kind`, écriture atomique 0600 | `zos-games/src/library.rs` | aller-retour v3, permissions, absence de fichier temporaire |
| Migration v1 -> v3 et v2 -> v3 sans perte | idem | état, `revision`, identifiant et référence Lutris conservés ; fichier réécrit en v3 |
| Migration au démarrage, y compris quand l'écriture échoue | `zos-games/src/manager.rs`, `tests/fiabilite.rs` | fichier v2 réécrit à l'ouverture ; panne d'écriture -> mémoire migrée, fichier intact, écriture suivante en v3 |
| Refus d'un fichier étranger (marqueur ACS) | `library.rs`, `tests/fiabilite.rs` | fichier `acs-registry` refusé, fichier intact |
| Version inconnue et fichier corrompu refusés sans réécriture | `tests/fiabilite.rs` | version 4, JSON invalide |
| Validation stricte à la lecture et à l'écriture | `zos-games/src/model.rs` | identifiant, titre, backend, référence, message d'erreur, statistiques incohérentes |
| Statistiques durables : temps de jeu, sessions, dernière session, code de sortie | `model.rs`, `library.rs`, `tests/launch.rs` | enregistrement, relecture depuis le fichier, comptage unique par lancement |
| Comptabilisation au lancement, à l'état et à l'arrêt | `manager.rs`, `tests/launch.rs` | `sessions`, `last_launch_at`, `last_end_at`, `last_exit_code` |

- Non vérifié : aucune installation Lutris réelle n'a été touchée. Les tests utilisent des répertoires temporaires,
  des fichiers synthétiques et des backends factices.
- Les métadonnées étaient persistées mais pas encore exposées par ACS : aucune opération ni aucun champ du registre
  ACS n'a été ajouté dans cette version (voir `docs/ROADMAP.md`). Fait en 0.5.2.

## 0.5.0 — Supervisabilité réelle d'un jeu Lutris (étape 4)

- `cargo test --workspace --locked` : **258 tests passés, 0 échec, 0 ignoré** ; rustfmt conforme ; clippy
  `-D warnings` sans avertissement.
- Fait et testé :

| Élément | Où | Tests |
|---|---|---|
| Lecture `/proc` confinée au même uid : `status`, `cmdline`, `environ` | `zos-lutris/src/procs.rs` | arborescence synthétique (uid, parent, arguments, ancre) |
| Contrôle de forme de l'ancre (alphanumériques et `-`, 64 max) | idem | 6 formes hostiles refusées |
| Ancre retrouvée dans la descendance de notre enfant seulement | idem | descendant retenu, processus étranger ignoré, mauvais uid ignoré |
| Détection d'une instance Lutris déjà lancée | idem | binaire en premier ou en deuxième argument, exclusion de notre PID |
| Code de retour lu dans `lutris-<uuid>` | idem | code présent, fichier absent, contenu non numérique, ancre invalide |
| Ancre réelle dans `/proc` | idem | processus réel porteur de `LUTRIS_GAME_UUID` trouvé, puis plus trouvé après son arrêt |
| Groupe de processus propre et arrêt du groupe | `zos-lutris/src/process.rs` | `sleep` réel arrêté par SIGTERM sur le groupe |
| Suivi par ancre quand le lanceur se termine | idem | enfant terminé, jeu vivant : état maintenu, puis arrêt par ancre |
| Code de retour du fichier temporaire | idem | code 7 lu après l'arrêt |
| Repli sur le PID enfant sans ancre | idem | code 0 et code 3 transmis |
| Refus de lancement si une instance Lutris tourne | `zos-modules/src/lutris.rs` | instance factice visible dans `/proc` -> `Refused` avec PID |

- Non vérifié : Lutris réel (absent de l'environnement), instance Lutris réelle et bus de session, jeu Windows
  via Wine/Proton, affichage. Les tests utilisent des scripts factices et de vrais processus `sleep`.

## 0.4.3 — Lancement et supervision des processus (étape 3)

- `cargo test --workspace --locked` : **246 tests passés, 0 échec, 0 ignoré** ; rustfmt conforme ; clippy
  `-D warnings` sans avertissement.
- Fait et testé :

| Élément | Où | Tests |
|---|---|---|
| Validation de l'identifiant Lutris (chiffres, 18 max, zéro initial refusé) | `zos-lutris/launcher.rs` | 2 tests, 15 formes hostiles refusées |
| URI `lutris:rungameid/<id>` uniquement | idem | forme attendue, absence de `;` et de slug |
| Environnement enfant reconstruit (`env_clear` + liste blanche) | idem | `LD_PRELOAD` et variable étrangère exclues, un seul PATH |
| Contrôle du binaire de lancement | idem | chemin relatif, non exécutable, lien changé |
| Backend Lutris : `verify` lit l'état réel, `launch` refuse un jeu non installé | `zos-modules/src/lutris.rs` | états, référence absente (`Refused`), jeu absent (`NotInstalled`) |
| Processus enfant réel : lancement sans shell, résolution du programme | `zos-lutris/tests/launch.rs` | exécutable factice, arguments et environnement observés |
| Supervision : suivi du PID, fin spontanée, code de sortie | `zos-games/src/supervisor.rs` | doublure de processus et deux processus réels (`exit 0`, `sleep 30`) |
| Arrêt propre : SIGTERM puis SIGKILL après 5 s | idem | doublure (ordre et délai) et processus réel `/bin/sh -c sleep` |
| Cycle complet par le gestionnaire : lancer, état, arrêt, relance | `zos-games/tests/launch.rs` | backend et processus factices |
| Refus d'un second lancement du même jeu (`Busy`) | idem | deux `launch` concurrents |
| Opérations ACS `GAME_LAUNCH`, `GAME_RUN_STATUS`, `GAME_STOP` | `zos-modules/src/games.rs` | niveau User, schéma, champs `F_RUN_STATE`, `F_STARTED_AT`, `F_EXIT_CODE` |
| `verify` accepté depuis `registered` | `zos-games/src/model.rs`, `tests/manager.rs` | transition autorisée, transitions interdites refusées |

- Non vérifié : le comportement d'une installation Lutris réelle (Lutris est absent de l'environnement), le cas d'une
  instance Lutris déjà lancée (détachement du processus), un jeu Windows via Wine/Proton, l'affichage graphique.
  Les tests de lancement utilisent un exécutable factice ; les tests d'arrêt utilisent un vrai processus `sleep`.

## 0.4.2 — Découverte des jeux Lutris (lecture seule)

- `cargo test --workspace --locked` : **223 tests passés, 0 échec, 0 ignoré** ; rustfmt conforme ; clippy
  `-D warnings` sans avertissement.
- Fait et testé :

| Élément | Où | Tests |
|---|---|---|
| Lecture de `pga.db` en lecture seule, tri par `id` | `zos-lutris/discovery.rs` | base synthétique, fichier 0400, fichier identique après lecture |
| Règle d'installation de Lutris (`installed` ET `configpath`) | idem | ligne installée, ligne sans `configpath`, ligne absente de la base |
| Slugs non uniques conservés distincts | idem | deux lignes de même slug, deux identifiants |
| Base absente, verrouillée, schéma inconnu | idem | `DatabaseMissing`, `DatabaseLocked`, `SchemaUnknown` avec colonnes manquantes |
| Résolution du chemin et `lutris.conf` | idem | défaut XDG, surcharge absolue, chemin relatif ignoré, `[lutris]` seul |
| Opération ACS `OP_LUTRIS_GAMES` | `zos-modules/lutris.rs` | liste, base absente, Lutris indisponible, schéma inconnu, niveau Public refusé |

- Non vérifié : une installation Lutris réelle (Lutris n'est pas installé ici) et le schéma 0.5.23. Les tests utilisent
  uniquement des bases synthétiques en répertoire temporaire. Aucun lancement de jeu n'est implémenté.

## Fiabilisation de GameManager — étape 2 (non publiée)

- Suite complète, `--locked` : **210 tests passés, 0 échec, 0 ignoré** ; rustfmt conforme ; clippy `-D warnings` sans avertissement ;
  `Cargo.lock` inchangé.
- 21 tests de fiabilité (`crates/zos-games/tests/fiabilite.rs`) : concurrence (lecture pendant une opération lente,
  double opération sur un jeu, jeux distincts en parallèle, désinstallation et vérification concurrentes, libération
  de la réservation après panique), pannes d'écriture (intention, résultat, désinstallation, vérification),
  interruptions (après suppression, avant suppression, pendant la préparation, état non observable), migration v1 -> v2,
  refus de version inconnue et de fichier corrompu sans réécriture, résidu de fichier temporaire.
- Reproduction sur l'étape 1 (sonde externe) : désinstallation interrompue après suppression -> au redémarrage, état
  `Installed` alors que le contenu a disparu (défaut confirmé). Deux `prepare` concurrents : un seul appel backend,
  mais le second reçoit `InvalidState` et est bloqué (pas de refus explicite `Busy`).
- Limites : les tests de l'étape 2 utilisent la nouvelle API et ne peuvent pas être exécutés sur le code de l'étape 1 ;
  la reproduction avant correction repose donc sur la sonde. Les tests de concurrence sont temporisés (délais de 400 à
  1000 ms) : ils peuvent être sensibles à une machine très chargée.
 — Z-OS_API v0.4.1

Seuls les éléments compilés **et** testés sont marqués « fait ». Les autres sont explicitement listés.

## Vérifié (dernière exécution)

- Toolchain : rustc/cargo 1.85.1, Linux x86_64.
- `cargo test --workspace` : **223 tests, 0 échec** (unitaires, intégration sur sockets réels, fuzzing par propriétés,
  GameManager, découverte Lutris).
- `cargo clippy --workspace --all-targets -- -D warnings` : aucun avertissement.
- `cargo fmt --all -- --check` : conforme.
- Binaire réel : serveur, requêtes de jeux (ajout, préparation, vérification, liste, désinstallation),
  rotation et révocation de clés sans redémarrage ; permissions 0600/0700 vérifiées.

## Fait et testé

| Élément | Où | Tests |
|---|---|---|
| Registre ACS v5 (61 identifiants, généré) | `acs/registry.tsv`, `zos-acs/registry.rs` | format, unicité, nombre, documentation |
| Protocole ACS v2 | `zos-acs` | aller-retour, clés, version prioritaire, champs inconnus, mauvaise version |
| Validation de schémas | `zos-acs/schema.rs` | types, bornes, requis, inconnus |
| Trousseau PSK (rotation, révocation, permissions) | `zos-crypto/keyring.rs` | création, relecture, rotation, révocation, permissions, doublons, deux clés actives |
| Handshake v2 et canal chiffré | `zos-crypto` | échange, mauvaise clé, identifiant falsifié, transcription, faible ordre, altération, rejeu |
| Transport Unix, framing | `zos-transport` | aller-retour, taille maximale, permissions |
| Anti-rejeu sur sockets réels | `tests/replay_socket.rs` | rejeu de trame, désordre, altération, session précédente, rejeu applicatif |
| Limites et délais | `tests/limits.rs` | saturation (C_BUSY), handshake muet, inactivité, durée maximale |
| Révocation sans redémarrage | `tests/transport.rs` | révocation et rotation sur socket |
| Dispatcher (routage, contrôle, schéma) | `zos-dispatch`, `tests/flow.rs` | opération inconnue, rejeu, horodatage, niveau, doublons |
| Fuzzing par propriétés | `tests/fuzz.rs` | 7 propriétés × 2000 cas |
| SystemMonitor sans blocage | `zos-modules/system.rs` | 100 lectures < 100 ms |
| ProcessList avec cache | `zos-modules/process.rs` | une mesure pour cinq requêtes, limite après cache |
| StorageList filtrée | `zos-modules/storage.rs` | pseudo-systèmes exclus, réels conservés |
| GameManager : modèle et transitions | `zos-games` | identifiants, titres, transitions autorisées et interdites |
| Bibliothèque persistée | `zos-games/library.rs` | sauvegarde, relecture, fichier absent, corruption, doublons |
| Backend natif confiné | `zos-games/native.rs` | cycle complet, identifiants hostiles, lien symbolique |
| GameManager : cycle de vie | `zos-games/tests/manager.rs` | cycle complet, transitions interdites, installation disparue, persistance |
| Opérations de jeux via ACS | `tests/games_acs.rs` | cycle complet, doublons, erreurs, Lutris signalé, liste |

## Partiel

- **GameManager, cycle de vie** : complet pour le backend natif. Le contenu d'un jeu est posé par l'utilisateur ;
  Z-OS_API ne télécharge ni n'extrait rien.
- **LutrisManager** : architecture et détection de l'outil uniquement. Préparation, vérification et désinstallation
  renvoient `NotImplemented`. Aucun lancement de jeu. Le comportement réel de Lutris n'a pas été vérifié : Lutris n'est
  pas installé sur l'environnement de développement.
- **SystemMonitor** : CPU mis à jour en arrière-plan ; la valeur reste à 0 pendant la première seconde, et n'a pas été
  vérifiée sous charge.
- **ProcessList** : cache de 2 s ; une seule mesure par fenêtre, sans contrôle de processus.
- **StorageList** : filtre fondé sur une liste fermée de types virtuels ; les types inconnus sont conservés.
- **Journalisation** : `tracing` sans filtre par variable d'environnement.

## Corrections post-audit (v0.4.1, non encore validées)

- Double détection Lutris supprimée : `zos-games` n'en contient plus ; l'adaptateur `LutrisGameBackend` (zos-modules)
  ne consulte que `zos-lutris`.
- `GameManager` : mémoire et disque ne divergent plus lorsque la persistance échoue (copie, persistance, commit).
- Tests : 182 passés, 0 échec ; 6 tests de désynchronisation vérifiés en échec avant correction.
- Compilation `--locked`, rustfmt et clippy `-D warnings` : conformes. `Cargo.lock` inchangé.
- Vérification binaire : statut Lutris, ajout et préparation d'un jeu Lutris (refus `C_BACKEND_ERROR`), jeu natif
  préparé et listé.

## Intégration Lutris — étape 1 : LutrisDetector (v0.4.1)

Fait et testé :

| Élément | Où | Tests |
|---|---|---|
| Détection : exécutable, chemin réel, propriétaire, nom, version, distribution | `crates/zos-lutris/src/detector.rs` | 19 scénarios avec doublures (`tests/detector.rs`) |
| Analyse des sorties dpkg, pacman, rpm | `crates/zos-lutris/src/owner.rs` | tests unitaires sur sorties de référence |
| Exécution sans shell, délai, sortie bornée | `crates/zos-lutris/src/runner.rs` | 6 tests réels (`tests/system.rs`) |
| Propriétaire réel via dpkg sur cette machine | `tests/system.rs` | `/usr/bin/dpkg` -> paquet `dpkg` ; fichier inexistant -> non possédé |
| Version amont et liste des versions validées | `crates/zos-lutris/src/version.rs` | tests unitaires |
| Distribution (`/etc/os-release`) | `crates/zos-lutris/src/os_release.rs` | tests unitaires |
| Opération ACS `OP_LUTRIS_STATUS` (User) | `crates/zos-modules/src/lutris.rs` | 4 tests de protocole (niveau, schéma, états) |
| Binaire réel | — | `zos-api request K2NTOPOF` -> `NotInstalled`, distribution `ubuntu` |

États produits par la détection : `NotInstalled`, `UnsupportedInstallType`, `UnsupportedPackage`, `UnvalidatedVersion`,
`Available`. Les états `DatabaseMissing`, `DatabaseLocked` et `SchemaUnknown` sont définis mais **ne sont pas encore
produits** (étapes suivantes).

Vérifications : `cargo test --workspace` -> 160 tests, 0 échec ; `cargo clippy --workspace --all-targets -- -D warnings`
sans avertissement ; `cargo fmt --all -- --check` conforme.

Non vérifié :
- Les sorties réelles de `pacman -Qo` et `rpm -qf` : `pacman` et `rpm` sont absents de l'environnement de développement.
  Les parseurs sont testés sur des sorties de référence documentées, pas sur une machine Arch ou Fedora.
- La détection d'une installation Lutris réelle : Lutris n'est pas installé, comme exigé.

Limites connues :
- Une distribution dérivée (Linux Mint, Pop!_OS, etc.) était refusée ici : seul `ID` était lu, pas `ID_LIKE`.
  Corrigé en 0.5.3 (`distro_from_family`).
- Une version 0.5.23 (Arch, Fedora) produit `UnvalidatedVersion` : son code n'a pas été lu.
- Un paquet dpkg supprimé mais dont la configuration subsiste est traité comme non possédé.

## Non fait

1. Modules : GameMetadata, ControllerManager, NetworkManager, BluetoothManager, AudioManager,
   UpdateManager, AccountManager. Le contrôle des processus est fait pour les jeux lancés par Z-OS_API
   (voir 0.4.3 et 0.5.0) ; il ne suit ni n'arrête un processus lancé hors de l'API, ni un jeu lancé avant un
   redémarrage (voir `docs/LUTRIS_SUPERVISION.md`).
2. Lutris réel : validation des commandes et des effets sur une installation Lutris.
3. Séparation des privilèges (`zos-priv`, polkit) : conception seulement, voir `docs/PRIVILEGES.md`.
4. Coupure immédiate des sessions lors d'une révocation.
5. Fuzzing guidé par la couverture (nightly requis).
6. Audit externe de la construction cryptographique.
7. Dispatcher asynchrone natif : les handlers restent synchrones, exécutés dans `spawn_blocking`.

## Corrections issues de la revue v0.3

- Version alignée à 0.4.0 partout ; version du protocole ACS passée à 2 (changement incompatible).
- Sortie stdout sans panique ; journal sans codes ANSI hors terminal ; répertoire de données créé à la demande.
- Registre généré depuis une source unique : code et documentation ne peuvent plus diverger.
- StorageList, ProcessList, tracing, anti-rejeu sur sockets, limites, rotation, fuzzing : traités et testés.
