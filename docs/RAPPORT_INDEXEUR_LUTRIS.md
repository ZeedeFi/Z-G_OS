# Rapport technique : indexeur et détection des jeux de Lutris

**Statut : étude de code uniquement.** Aucun code de Z-OS_API n'a été modifié. Aucun paquet n'a été installé.
Lutris n'a pas été exécuté.

## 0. Méthode, périmètre et limites

- **Source étudiée** : paquet Debian/Ubuntu `lutris` version **0.5.14-2**, architecture `all`, téléchargé avec
  `apt-get download` et extrait dans `/tmp/lutris-src/` (lecture seule, aucune installation).
  Le code Python est installé dans `/usr/lib/python3/dist-packages/lutris/` (chemin Debian). Licence du paquet :
  **GPL-3.0-or-later** (fichier `usr/share/doc/lutris/copyright`).
- **Références** : fichier, fonction et numéro de ligne tels qu'observés dans cette extraction. Tous les chemins sont
  relatifs à `lutris/` dans le paquet.
- **Non étudié** : les paquets Arch (pacman) et Fedora (RPM). Ils ne sont pas téléchargeables depuis les sources autorisées
  de cet environnement. Les chemins d'installation, de paquet et de version peuvent différer.
- **Non vérifié** : le comportement à l'exécution. Le code est lu, pas exécuté. Les conclusions sur le comportement
  viennent de la lecture du code et doivent être confirmées sur une installation réelle.

## 1. Corrections de nos hypothèses précédentes

Cette étude invalide trois points de nos propositions précédentes :

1. **`lutris lutris:<slug>` est dangereux.** Sans action explicite, si le jeu n'est pas installé, Lutris ouvre la
   fenêtre d'installation (`gui/application.py`, L641-654). Il ne faut donc jamais utiliser la forme sans action.
   Voir §8.
2. **`LUTRIS_SKIP_INIT` ne protège pas la base.** La variable n'évite que le dialogue de mise à jour des runtimes
   (`gui/application.py` L315, `show_update_runtime_dialog`). `init_lutris()` est appelée à chaque commande
   (`gui/application.py` L437), donc `syncdb()` migre la base dans tous les cas.
   La variable est aussi utilisée par les raccourcis du bureau (`util/xdgshortcuts.py` L73).
3. **Le CLI modifie la base.** `run_all_checks()` appelle `fill_missing_platforms()` (`startup.py` L126-138), qui écrit
   via `save_platform()`. Le démarrage appelle `syncdb()`. **Z-OS_API ne doit jamais appeler le CLI pour lire un état.**

## 2. Cartographie : Lutris n'a pas d'indexeur séparé

Lutris n'a pas de service d'indexation. Sa « bibliothèque » est la base SQLite `pga.db` et ses tables.
La découverte de jeux se fait donc de trois façons :

| Mécanisme | Où | Rôle | Concerne Z-OS_API ? |
|---|---|---|---|
| Table `games` | `database/schema.py` | Source de vérité de la bibliothèque | **Oui** |
| Table `service_games` | `database/schema.py` L105-147 ; `services/service_game.py` L28-44 | Cache des jeux disponibles sur les services en ligne | Non (distant) |
| Scanners et `util/game_finder.py` | `scanners/lutris.py` ; `util/game_finder.py` L17-49 | Import ou détection pendant une installation | Non |

- `scanners/lutris.py` lit l'API en ligne (`from lutris.api import get_api_games`, L7) et les dossiers
  déjà utilisés (`get_used_directories`, L64-69). C'est un outil de réimport, pas un index local.
- `util/game_finder.py` cherche un exécutable dans un dossier avec `magic` (`find_linux_game_executable`, L17-49). Ce
  mécanisme sert aux installeurs, jamais à construire la bibliothèque.

**Conclusion** : pour un jeu installé, la seule vérité locale est la ligne de la table `games`.

## 3. Localisation des données

Définitions dans `settings.py` (L19-38) :

| Donnée | Chemin par défaut | Surcharge possible |
|---|---|---|
| Configuration | `$XDG_CONFIG_HOME/lutris/` (`CONFIG_DIR`, L19) | — |
| Fichier de réglages | `CONFIG_DIR/lutris.conf` (`CONFIG_FILE`, L20) | — |
| Données | `$XDG_DATA_HOME/lutris/` (`DATA_DIR`, L23) | — |
| Base | `DATA_DIR/pga.db` (`PGA_DB`, L36-38) | clé `pga_path`, section `[lutris]` |
| Configurations de jeux | `CONFIG_DIR/games/<configpath>.yml` (`GAME_CONFIG_DIR`, L27) | — |
| Runners | `DATA_DIR/runners/` (`RUNNER_DIR`, L24) | clé `runner_dir` |
| Cache | `$XDG_CACHE_HOME/lutris/` (`CACHE_DIR`, L26) | clé `cache_dir` |

**Lecture de `lutris.conf`** : `util/settings.py` utilise `configparser`. La méthode `read_setting` (L22-33) lit
la section `lutris` et renvoie une valeur par défaut si la clé ou la section est absente.
Z-OS_API doit donc lire `pga_path` dans `lutris.conf` avant d'ouvrir la base.

## 4. Accès à la base SQLite

### 4.1 Connexion et verrouillage (`database/sql.py`)
- `db_cursor.__enter__` (L17-20) : `sqlite3.connect(self.db_path)`, sans mode lecture seule, sans délai d'attente
  explicite, sans PRAGMA.
- `DB_LOCK` (L8) : verrou `threading.RLock` **interne au processus Lutris**. Il ne protège pas contre un autre processus.
- Lutris n'active pas WAL. Une lecture pendant une écriture de Lutris peut donc renvoyer `database is locked`.

### 4.2 Schéma de la table `games` (`database/schema.py`, L5-104)

Colonnes déclarées, dans l'ordre (L7-103) : `id` (INTEGER, clé primaire, L7-11), `name`, `sortname`, `slug`,
`installer_slug`, `parent_slug`, `platform`, `runner`, `executable`, `directory`, `updated` (DATETIME), `lastplayed`,
`installed`, `installed_at`, `year`, `configpath`, `has_custom_banner`, `has_custom_icon`, `has_custom_coverart_big`,
`playtime` (REAL), `hidden`, `service`, `service_id`, `discord_id`.

Notes :
- `field_to_string` (L188-195) ajoute `PRIMARY KEY` aux colonnes marquées `indexed`. Seul `id` l'est dans `games`.
- **La table ne contient pas de colonne `uuid`.** Le `LUTRIS_GAME_UUID` (`command.py` L129) est un identifiant
  temporaire d'un lancement, pas une clé de bibliothèque.

### 4.3 Migrations (`database/schema.py`)
- `migrate` (L207-231) : si la table existe, elle ajoute les colonnes manquantes (`sql.add_field`). Elle ne supprime
  et ne renomme rien. Si la table n'existe pas, elle la crée (`create_table`, L198-204).
- `syncdb` (L234-238) : applique cette migration à toutes les tables de `DATABASE`.
- Le dossier `migrations/` contient des migrations de données (`migrate_hidden_ids.py`, `migrate_sortname.py`,
  `migrate_steam_appids.py`, `migrate_banners.py`, `mess_to_mame.py`, `retrieve_discord_appids.py`).

**Conséquence** : une base créée par une ancienne version peut ne pas avoir certaines colonnes. Z-OS_API doit lire
`PRAGMA table_info(games)` et traiter les colonnes absentes comme des valeurs inconnues.

### 4.4 Requêtes utilisées par Lutris
- `get_games` (`database/games.py` L14-27) et `get_games_where` (L30-79) : `SELECT * FROM games` avec filtres.
- `get_game_by_field` (L120-127) : n'accepte que `slug`, `installer_slug`, `id`, `configpath`, `name`.
  Il renvoie **la première ligne** trouvée. La requête n'a pas de `ORDER BY` : l'ordre est donc indéfini.
- `get_games_by_slug` (L135-137) : renvoie toutes les lignes pour un slug.

## 5. Configurations de jeu (`configpath`)

- `make_game_config_id` (`config.py` L14-16) : `f"{slug}-{int(time.time())}"`. Le suffixe est un horodatage en
  secondes. L'identifiant est unique en pratique, mais **n'est pas stable**, et il change à chaque écriture.
- `write_game_config` (L19-25) écrit `CONFIG_DIR/games/<configpath>.yml`.
- `duplicate_game_config` (L28-35) copie un fichier et lui donne un nouvel identifiant.
- Lecture par le jeu : `Game.config` (`game.py` L314-320) crée un `LutrisConfig` à partir de `game_config_id`,
  seulement si `is_installed` est vrai.

**Z-OS_API ne doit pas lire ni exécuter le YAML** (règle de sécurité). Le `configpath` ne sert qu'à vérifier que le
fichier de configuration existe.

## 6. Identification des jeux et doublons

### 6.1 Règles de Lutris pour retrouver une ligne

`get_matching_game` (`database/games.py` L186-204) :
1. Si `id` est fourni, la ligne est retrouvée par `id` (L189-192).
2. Sinon, la recherche se fait **par slug** (L194-197), puis :
   - jeu **installé** : même slug **et** même `configpath` (L198-200) ;
   - jeu **non installé** : même slug **et** même `runner`, ou runner inconnu (L201-203).

`add_or_update` (L161-172) et `update_existing` (L175-183) appliquent ces règles. **Lutris peut donc fusionner
deux jeux non installés de même slug et de même runner.**

### 6.2 Slugs
- `add_game` (L140-145) : `slug` est dérivé de `name` avec `slugify` s'il est absent.
- `get_game_for_service("lutris", appid)` (L96-98) : **le slug est l'identifiant** pour les jeux Lutris.
- `get_service_games` (L105-117) : pour le service `lutris`, la liste des jeux installés est une liste de **slugs**.
- Un `_SERVICE_CACHE` en mémoire (L10-11) est réutilisé pendant 1 seconde.

### 6.3 Ce que cela implique
- Deux installations du même jeu (même slug, `configpath` différents) sont distinguables par `id`, pas par slug.
- C'est le problème observé par BoilR (ticket #386 du dépôt BoilR, source tierce non lue dans son code).
- `rungame/<slug>` peut lancer une ligne quelconque parmi plusieurs (voir §8).

## 7. Distinguer installé, désinstallé et indisponible

### 7.1 Installé
`Game.__init__` (`game.py` L83-84) :
```
game_config_id = configpath or ""
is_installed   = bool(installed and game_config_id)
```
Une ligne avec `installed = 1` mais sans `configpath` n'est **pas** considérée comme installée.

### 7.2 Comment un jeu devient installé
Les écritures viennent des services et de l'import :
- `services/base.py` `simple_install` (L298-313) : `installed=1`, `configpath` (L307-309).
- `gui/dialogs/game_import.py` L262-270 : même schéma.
- `services/origin.py`, `egs.py`, `ea_app.py`, `ubisoft.py`, `battlenet.py` : même schéma.

### 7.3 Comment un jeu cesse d'être installé
`Game.remove` (`game.py` L375-403) :
- L382 : `UPDATE games SET installed=0, runner='' WHERE id=?`. **Le runner est effacé.**
- L385-386 : supprime les raccourcis du bureau (`xdgshortcuts.remove_launcher`) et le raccourci Steam
  (`remove_steam_shortcut`). Ce sont des effets de bord sur le système.
- L399-400 : si `playtime` est nul, `delete()` **supprime la ligne**. Le jeu disparaît alors de la base.

`Game.delete` (L405-412) refuse de supprimer une ligne encore installée.

**Conséquence** : un jeu désinstallé peut être soit une ligne `installed = 0`, soit une ligne absente. Un jeu
jamais joué puis désinstallé n'a plus de trace dans la base.

### 7.4 Indisponible
**La base ne contient pas cet état.** Lutris le calcule au lancement, à partir du runner et des fichiers :
- `runner.is_installed()` (`runners/runner.py` L410-414) : vrai si l'exécutable du runner existe
  (`get_executable`, L164), ou si une application Flatpak du runner est installée.
- `get_config_error` (`game.py` L277-299) énumère les erreurs possibles : `RUNNER_NOT_INSTALLED`, `NO_BIOS`,
  `FILE_NOT_FOUND`, `NOT_EXECUTABLE`, `PATH_NOT_SET`, `CUSTOM`.
- `check_launchable` (L477-485) : refuse si `is_installed` est faux ou si la ligne n'est pas en base.

Z-OS_API peut vérifier seulement : la présence de la ligne, `installed`, `configpath` non vide, l'existence du
fichier YAML, l'existence de `directory`, et la présence du champ `runner`. Les erreurs de runner ne sont
observables qu'au lancement.

## 8. Lancement : formes de commande

`gui/application.py` (L596-689) et `api.py` (L327-378) :

| Forme | Résolution | Comportement | Statut |
|---|---|---|---|
| `lutris lutris:rungameid/<id>` | `get_game_by_field(id, "id")` (L605-608) | Lance le jeu d'identifiant `id`. Pas d'installation. | **Retenue** |
| `lutris lutris:rungame/<slug>` | `get_game_by_field(slug, "slug")` (L609-612) | Lance la **première** ligne ayant ce slug. Ambigu en cas de doublon. | Refusée |
| `lutris lutris:install/<slug>` | (L613-617) | Ouvre l'installeur. | **Interdite** (décision 1) |
| `lutris lutris:<slug>` (sans action) | (L618-624), puis (L641-654) | Si installé : **boîte de dialogue** « installer ou jouer » (L641-650). Si non installé : **installation** (L651-654). | **Interdite** |

Vérifications côté Lutris avant le lancement : `check_launchable` (L671) puis `launch_ui_delegate.check_game_launchable`
(L675), puis synchronisation des sauvegardes si elle est configurée (L679-681).

Format de l'URI (`api.py` L340-365) : `lutris:<action>/<slug>[/<config>][?revision=…]`. Un `slug` peut prendre la forme
`service:appid` (L361-365). Z-OS_API n'utilise jamais ces formes.

**Important** : le lancement passe par l'application graphique Lutris (`Gtk.Application`, `gui/application.py`). Il
faut donc vérifier si un affichage est nécessaire. C'est à tester (§12).

## 9. Mise à jour de l'index après installation ou suppression

- Lutris écrit directement dans la base (`UPDATE` / `INSERT`). Les écritures sont faites avec `db_cursor`.
- Les mises à jour de l'interface reposent sur des signaux internes au processus : `game-updated` (`game.py` L458),
  `game-removed` (L403, L411).
- **Aucun mécanisme de notification externe n'a été trouvé** dans le code lu (pas de surveillance du fichier, pas de
  socket). Un processus externe doit donc relire la base.
- Il n'y a pas de cache persistant. Le cache `_SERVICE_CACHE` (`database/games.py` L10-11) est en mémoire et ne dure
  qu'une seconde.

**Pour Z-OS_API** : relire la base à chaque découverte, et détecter les changements par comparaison des lignes
(`id`, `installed`, `configpath`, `runner`, `directory`).

## 10. Fiabilité des champs

| Champ | Écrit par | Fiabilité pour Z-OS_API | Justification |
|---|---|---|---|
| `id` | SQLite (clé primaire) | **Haute** pendant la vie de la base | Stable tant que la base n'est pas recréée. Réutilisable après suppression : SQLite peut réutiliser un identifiant maximal supprimé. **À vérifier.** |
| `installed` | Lutris à l'installation et à la suppression | **Haute** | Écrit par Lutris dans les flux connus. |
| `configpath` | Lutris à l'installation | **Haute** pour l'existence ; **basse** pour la stabilité | Le suffixe horodaté change à chaque copie. |
| `runner` | Lutris | Moyenne | Effacé à la désinstallation (L382). |
| `slug` | Dérivé du nom à la création | **Basse** comme identifiant | Non unique (§6). Peut ne plus correspondre au nom. |
| `name` | Lutris | Moyenne | Modifiable par l'utilisateur. |
| `directory` | Lutris à l'installation | **Basse** pour l'existence | Lutris ne vérifie pas que le dossier existe. |
| `executable` | **Personne** en 0.5.14 | **Nulle** | La colonne existe dans le schéma (`schema.py` L40-43), mais aucun code d'écriture n'a été trouvé. |
| `platform` | Dérivé du runner (`set_platform_from_runner`) | Moyenne | Réparé au démarrage par `fill_missing_platforms`. |
| `service`, `service_id` | Services à l'installation | Haute pour les jeux de service | Seuls les jeux importés les renseignent. |
| `playtime`, `lastplayed` | Lutris au lancement | Informatif | Non lié à l'installation. |
| `year`, `sortname`, `updated`, `installed_at` | Lutris | Informatif | Non utilisés pour l'identité. |
| `service_games` | Synchronisation avec les services en ligne | **Basse** | Cache distant, peut être obsolète. |

## 11. Sortie structurée officielle (`lutris -l -j`)

`gui/application.py` L456-466 et L848-875. Champs JSON : `id`, `slug`, `name`, `runner`, `platform`, `year`,
`directory`, `hidden`, `playtime` (texte), `lastplayed` (texte). **Absents** : `installed`, `configpath`, `service`,
`service_id`, `executable`.

- `-o` / `--installed` filtre sur `installed = 1` (L457-458), **sans** vérifier `configpath`. Le résultat peut donc
  diverger de `Game.is_installed` (§7.1).
- Commande lourde : elle exécute `run_all_checks()` et la migration (§1). **Non retenue pour la lecture.**

**Décision proposée** : lecture directe de `pga.db` en lecture seule. Le CLI sert seulement à valider nos résultats
sur une installation de test.

## 12. Installations compatibles : détection du type de paquet

Périmètre validé : paquets système uniquement (pacman, dpkg/apt, rpm). Flatpak et Snap sont exclus.

Ce rapport ne décrit que le **Debian/Ubuntu** (paquet étudié). Pour les autres, à valider :

| Gestionnaire | Commande de requête (lecture seule) | Statut |
|---|---|---|
| dpkg / apt | `dpkg-query -W -f='${Status} ${Version}' lutris` puis `dpkg -S <chemin du binaire>` | Commandes standards, **non exécutées ici** |
| pacman | `pacman -Q lutris` puis `pacman -Qo <chemin>` | **Non étudié**, à valider sur Arch |
| rpm | `rpm -q lutris` puis `rpm -qf <chemin>` | **Non étudié**, à valider sur Fedora |

Exclusion Flatpak/Snap : résoudre le chemin réel du binaire `lutris` (`realpath`) et rejeter tout chemin situé sous
`/var/lib/flatpak`, `~/.local/share/flatpak`, `/snap`, ou les chemins de wrapper Flatpak. Un exécutable trouvé dans le
PATH mais non attribué à un paquet système est considéré comme **non compatible**.

Chemin de la base : `XDG_DATA_HOME` peut pointer vers un dossier Flatpak. La détection doit se faire **après**
vérification du type d'installation.

## 13. Compatibilité entre versions

- Une seule version a été étudiée : **0.5.14**.
- Le schéma évolue par ajout de colonnes (§4.3). Les colonnes présentes dans cette version ne sont pas forcément
  présentes dans les versions antérieures ou postérieures.
- Lutris appelle `syncdb()` à chaque démarrage. Une version plus récente peut donc ajouter des colonnes ; une version plus
  ancienne peut ne pas avoir `year`, `sortname`, `hidden`, `service`, `discord_id`, `has_custom_*`.
- Lecture recommandée : `PRAGMA table_info(games)`, puis lecture uniquement des colonnes présentes. Les colonnes
  inconnues sont signalées comme telles.
- La version de Lutris doit être relevée à partir du paquet (`dpkg-query`, `pacman -Q`, `rpm -q`), et non via la
  commande `lutris -v` (qui démarre l'application).

## 14. Limites et risques

1. Lecture de `pga.db` pendant que Lutris écrit : `SQLITE_BUSY` possible. Lecture avec délai d'attente et
   relance bornée.
2. La base peut être verrouillée ou incohérente pendant une migration.
3. `id` peut être réutilisé après suppression (à vérifier). Z-OS_API doit conserver son propre historique des
   identifiants.
4. Pas de notification externe : détection par relecture seulement.
5. Le lancement exige l'application graphique Lutris et peut échouer sans affichage (à tester).
6. Les erreurs de runner ne sont visibles qu'au lancement.
7. Les YAML de configuration peuvent contenir des commandes. Z-OS_API ne les lit pas et ne les exécute jamais.
8. Licence GPL-3.0-or-later : aucune ligne de code de Lutris ne doit être copiée. Seuls les faits (noms de tables,
   chemins, formes de commande) sont réutilisés, et doivent être réécrits dans notre code.

## 15. Ajustements proposés au plan précédent

- **Étape 3 (lecture)** : lecture de `pga.db` par `rusqlite` en lecture seule, après résolution du chemin dans
  `lutris.conf` (§3). Jamais de CLI pour lire.
- **Identité** : clé interne Z-OS = clé Z-OS générée ; `lutris_id` = `games.id` ; slug seulement affiché.
- **Installé** : `installed = 1` **et** `configpath` non vide (§7.1). Un cas `installed = 1` sans `configpath` est
  signalé comme incohérent.
- **Lancement** : uniquement `lutris lutris:rungameid/<id>`, après vérification de l'installation dans la base. Jamais
  `rungame`, jamais la forme sans action.
- **Écriture** : aucune écriture dans `pga.db`, jamais.
- **Migration** : Z-OS_API ne déclenche jamais `syncdb()`.

## 16. Index des références

| Fichier | Fonctions / éléments | Lignes |
|---|---|---|
| `settings.py` | `CONFIG_DIR`, `DATA_DIR`, `RUNNER_DIR`, `CACHE_DIR`, `GAME_CONFIG_DIR`, `PGA_DB` | 19-38 |
| `util/settings.py` | `SettingsIO`, `read_setting` | 8-33 |
| `database/schema.py` | `DATABASE` (table `games`) ; `get_schema` ; `field_to_string` ; `create_table` ; `migrate` ; `syncdb` | 5-104 ; 163-185 ; 188-195 ; 198-204 ; 207-231 ; 234-238 |
| `database/sql.py` | `DB_LOCK` ; `db_cursor` ; `db_select` | 8 ; 11-24 ; 74 |
| `database/games.py` | `get_games` ; `get_games_where` ; `get_game_for_service` ; `get_service_games` ; `get_game_by_field` ; `get_games_by_slug` ; `add_game` ; `add_or_update` ; `update_existing` ; `get_matching_game` ; `delete_game` | 14-27 ; 30-79 ; 96-103 ; 105-117 ; 120-127 ; 135-137 ; 140-145 ; 161-172 ; 175-183 ; 186-204 ; 207-209 |
| `game.py` | `__init__` (chargement, `is_installed`) ; `config` ; `runner` ; `remove` ; `delete` ; `save` ; `check_launchable` ; `launch` ; `start_game` ; `get_config_error` | 71-118 (L76, L83-84) ; 314-320 ; 345-356 ; 375-403 (L382, L385-386, L399-400) ; 405-412 ; 423-458 ; 477-485 ; 669-703 ; 705-735 ; 277-299 |
| `config.py` | `make_game_config_id` ; `write_game_config` ; `duplicate_game_config` | 14-16 ; 19-25 ; 28-35 |
| `runners/runner.py` | `get_executable` ; `is_installed` | 164 ; 410-414 |
| `services/base.py` | `simple_install` | 298-313 |
| `services/service_game.py` | `ServiceGame.save` | 28-44 |
| `gui/application.py` | aide des URI ; listes `-l`/`-o`/`-j` ; `print_game_list` ; `print_game_json` ; `LUTRIS_SKIP_INIT` ; `init_lutris` ; dispatch rungame/rungameid/install ; `InstallOrPlayDialog` ; lancement | 110-114 ; 456-466 ; 835-846 ; 848-875 ; 315 ; 437 ; 596-624 ; 641-654 ; 676-689 |
| `api.py` | `parse_installer_url` | 327-378 (scheme 338-339 ; parties 348-359 ; service 361-365) |
| `startup.py` | `fill_missing_platforms` ; `run_all_checks` ; `init_lutris` (appel de `syncdb`) | 126-138 ; 141-156 ; fonction `init_lutris` |
| `util/xdgshortcuts.py` | variable `LUTRIS_SKIP_INIT` dans l'entrée `Exec` | 73 |
| `command.py` | `LUTRIS_GAME_UUID` | 129 |
| `scanners/lutris.py` | `get_used_directories` ; `scan_directory` ; import API | 64-69 ; 78 ; 7 |
| `util/game_finder.py` | `find_linux_game_executable` ; `find_windows_game_executable` | 17-49 ; 79-104 |
| `gui/dialogs/game_import.py` | écriture `installed=1` et `configpath` | 262-270 |
