# Étude technique : BoilR, Lutris, SteamGridDB

Statut : **étude documentaire uniquement**. Aucun code d'intégration n'a été écrit, et aucune fonctionnalité décrite ici
n'a été testée. Lutris n'est pas installé sur l'environnement de développement, et aucune clé SteamGridDB n'est disponible.

## 0. Méthode et niveau de preuve

Chaque affirmation porte un niveau de confiance :

- **[Officiel]** : documentation du projet lui-même (README, fichier de configuration, aide de la ligne de commande).
- **[Source lue]** : extrait de code ou de fichier lu dans une source publique, sans exécution.
- **[Tiers]** : description par un tiers (SDK, crate, copie de documentation, article). À confirmer.
- **[Non vérifié]** : hypothèse ou information incomplète.

Limite d'accès : GitHub refuse l'accès automatisé aux arborescences (`ROBOTS_DISALLOWED`), et le code du module Lutris de
BoilR n'a pas pu être lu. Il n'est donc pas décrit ici ; seul son comportement observable l'est.

## 1. BoilR

### 1.1 Identité
- Dépôt : `PhilipK/BoilR`, workspace Rust. Crates : `crates/boilr-core` (logique) et `apps/boilr-tauri` (interface). **[Officiel]**
- Licence : double licence MIT ou Apache-2.0, au choix de l'utilisateur. **[Officiel]**
- Principe : ajouter les jeux d'autres lanceurs à la bibliothèque Steam en tant que « raccourcis tiers » (non-Steam
  shortcuts), sans rien installer côté Steam. **[Officiel]**
- Configuration : fichier `config.toml`, créé à la première exécution. **[Officiel]**

### 1.2 Détection des jeux
BoilR interroge chaque lanceur séparément. Chaque lanceur a son propre adaptateur, configuré par une section `[nom]` du
fichier `config.toml` (`enabled`, `location`, `executable`, `create_symlinks`). **[Officiel]**

Pour Lutris, la seule option documentée est `executable` (défaut `"lutris"`, supposé dans le PATH). **[Officiel]**
La plupart des lanceurs sont listés comme fonctionnant sous Linux natif, Flatpak, ou les deux. **[Officiel]**
Le Flatpak Lutris impose de fermer Lutris avant l'import. **[Officiel]**

### 1.3 Identification des jeux
- BoilR ne fusionne pas les jeux sur leur nom. Le ticket **#386** montre qu'il peut en perdre : deux installations du même
  jeu GOG via Lutris ne donnent qu'un seul raccourci accessible. **[Officiel, ticket]**
- Le correctif de l'issue **#371** (v1.9.3, « Lutris games would not be found ») indique que la détection Lutris a déjà
  régressé. **[Officiel, release notes]**

Conséquence pour Z-OS_API : l'identifiant d'un jeu Lutris ne peut pas être le slug seul (voir §2.3).

### 1.4 Commandes de lancement
Le raccourci Steam pointe vers un exécutable et des options de lancement. Pour un lanceur, la commande est en pratique
l'appel du lanceur avec l'identifiant du jeu. **[Non vérifié pour BoilR précisément]**

Une copie de la documentation BoilR indique que, sous Steam Flatpak, les raccourcis passent par `flatpak-spawn --host`
pour sortir du bac à sable. **[Tiers]**

### 1.5 Plateformes
Liste de lanceurs supportés par plateforme (Windows, Linux natif, Linux Flatpak). Playnite, Game Pass, Amazon Games ne
sont disponibles que sous Windows. **[Officiel]**

### 1.6 Illustrations
- Téléchargement optionnel depuis SteamGridDB, activé par `[steamgrid_db] enabled = true`. **[Officiel]**
- Clé d'authentification dans `auth_key`, obligatoire si la fonction est active. **[Officiel]**
- Option `prefer_animated` : préférer les images animées aux images statiques. **[Officiel]**
- Côté Steam, l'option `optimize_for_big_picture` élargit les icônes au détriment du ratio en mode bureau. **[Officiel]**

Le rapport de la copie de la documentation indique que BoilR demande des grilles statiques de dimensions `460x215` (ratio
d'en-tête Steam), et préfère le PNG au JPG. **[Tiers]**

### 1.7 Ce que BoilR ne fait pas
- Il ne télécharge ni n'installe de jeu.
- Il ne lit pas les jeux Lutris via l'API de Lutris, mais via les fichiers locaux (voir §2).
- Il n'a pas d'identifiant stable pour une installation donnée (voir §1.3).

## 2. Lutris

### 2.1 Fichiers et répertoires

| Élément | Emplacement | Source |
|---|---|---|
| Base de la bibliothèque | `~/.local/share/lutris/pga.db` (SQLite) | [Officiel] |
| Configuration du client | `~/.config/lutris/` (`lutris.conf`) | [Officiel] |
| Configuration par défaut | `~/.config/lutris/system.yml` | [Officiel] |
| Configuration par runner | `~/.config/lutris/runners/*.yml` | [Officiel] |
| Configuration par jeu | `~/.config/lutris/games/*.yml` | [Officiel] |
| Runners téléchargés | `~/.local/share/lutris/runners/*` | [Officiel] |
| Bannières | `~/.local/share/lutris/banners/*.jpg` | [Officiel] |
| Icônes | `~/.local/share/icons/hicolor/128x128/apps/lutris_*.png` | [Officiel] |
| Jeton de connexion au site | `~/.cache/lutris/auth-token` | [Officiel] |

Priorité des configurations : **jeu > runner > système**. **[Officiel]**

### 2.2 Schéma de `pga.db`

Requête de lecture observée dans un outil tiers :
`SELECT name, slug, platform, runner, directory, configpath FROM games`. **[Source lue : Ludusavi]**

Les colonnes listées dans une structure de données d'une implémentation tierce (Go) sont : `id`, `name`, `sortname`,
`slug`, `installer_slug`, `parent_slug`, `platform`, `runner`, `executable`, `directory`, `updated`, `lastplayed`,
`installed`, `installed_at`, `configpath`, `has_custom_banner`, `has_custom_icon`, `has_custom_coverart_big`, `playtime`,
`hidden`, `service`, `service_id`, `discord_id`. **[Tiers] — à vérifier sur un `pga.db` réel.**

Points clés :
- `id` est la clé primaire de la table. **[Source lue, confirmée par le ticket Lutris #5407]**
- `slug` **n'est pas unique** : deux lignes peuvent partager un slug, par exemple deux configurations du même jeu.
  **[Officiel, ticket Lutris #5407]**
- `configpath` désigne le fichier `games/<configpath>.yml`. Une ligne sans `configpath` est ignorée par Ludusavi.
  **[Source lue]**
- L'ouverture doit être **en lecture seule** : une écriture concurrente avec Lutris en cours d'exécution risque de corrompre
  la base. **[Officiel, implicite ; à confirmer]**

### 2.3 Identité d'un jeu Lutris
Trois clés candidates :

| Clé | Unique ? | Stable ? | Utilisable pour lancer ? |
|---|---|---|---|
| `slug` | non | oui | oui (forme officielle) |
| `id` (table `games`) | oui | oui tant que la base n'est pas réinitialisée | oui (forme tierce, voir §2.5) |
| `configpath` | oui (en pratique) | oui | non directement |

**Choix proposé** : clé interne = `id` de la ligne. Le slug est conservé comme information d'affichage et comme argument de
lancement.

### 2.4 Lignes de commande

Options officielles **[Officiel]** :

| Option | Effet |
|---|---|
| `-l`, `--list-games` | liste les jeux de la base |
| `-o`, `--installed` | limite la liste aux jeux installés |
| `-j`, `--json` | sortie JSON |
| `-a`, `--list-all-service-games` | jeux de tous les services |
| `--list-service-games` | jeux d'un service donné |
| `--list-runners`, `--list-wine-versions` | runners connus |
| `-e`, `--exec` | exécute un programme avec le runtime Lutris |
| `-b`, `--output-script` | génère un script bash pour lancer un jeu sans le client |
| `-i`, `--install` | installe depuis un fichier YAML |
| `--reinstall` | réinstalle un jeu |
| `--dest` | dossier d'export ou d'import |

Lancement : `lutris lutris:<slug>` installe le jeu s'il ne l'est pas, sinon le lance. **[Officiel]**

### 2.5 Lancement par identifiant
Un crate Rust tiers (`lib_game_detector`) construit la commande `lutris lutris:rungameid/<id>` avec la variable
d'environnement `LUTRIS_SKIP_INIT=1`. **[Tiers]**

La documentation officielle ne décrit que la forme `lutris:<slug>`. **[Non vérifié]** : la forme `rungameid` et l'effet de
`LUTRIS_SKIP_INIT` doivent être testés sur une installation réelle avant d'être utilisés. Tant que ce n'est pas fait,
Z-OS_API utilise la forme officielle.

### 2.6 Fichiers YAML
Le contenu des fichiers `games/*.yml` (chemin de l'exécutable, options, runner) n'a pas été lu. Lutris les écrit lui-même,
et les ajustements se font depuis le client. **[Officiel : « no need to manually edit these files »]**

**Règle de sécurité** : ces fichiers sont des données. Z-OS_API ne doit jamais exécuter une commande lue dedans ; le
lancement passe par `lutris lutris:<slug>` uniquement.

### 2.7 Limitations
- Format de `pga.db` non garanti stable par le projet. **[Non vérifié]**
- Le Flatpak Lutris a un chemin de données différent et nécessite de fermer Lutris avant la lecture. **[Officiel, README
  de BoilR ; chemin exact non vérifié]**
- Lutris peut écrire sa base pendant que Z-OS_API la lit. Lecture seule et tolérance aux erreurs obligatoires.

## 3. SteamGridDB

### 3.1 API
- URL de base : `https://www.steamgriddb.com/api/v2`. **[Tiers, concordant dans plusieurs SDK]**
- Authentification : en-tête `Authorization: Bearer <clé>`, clé obtenue dans les préférences du compte. **[Tiers]**
- Documentation officielle de l'API : **non accessible dans cette session** (aucune page n'a pu être lue directement).

Points d'entrée observés dans des SDK et scripts tiers :

| Usage | Point d'entrée observé | Statut |
|---|---|---|
| Recherche par nom | `GET /search/autocomplete/{terme}` | [Tiers] |
| Grilles d'un jeu | `GET /grids/game/{id}?dimensions=…&types=static` | [Tiers] |
| Héros d'un jeu | `GET /heroes/game/{id}` | [Tiers] |
| Logos | `GET /logos/game/{id}` | [Tiers] |
| Recherche par identifiant Steam | `…/games/steam/{appid}` (le SDK Java expose `getGridsBySteamAppId`) | [Non vérifié] |

Paramètres de filtrage observés : `dimensions`, `types`, `styles`, `mime`. **[Tiers]**

Crate Rust tiers `steamgriddb_api` 0.3.1 : client en lecture seule, `reqwest` + `serde`, URL de base modifiable. **[Tiers]**
Sa licence n'a pas été vérifiée.

### 3.2 Limites
- Quotas et limites de débit : **non documentés dans cette session**. Il faut les lire sur la documentation officielle
  avant de concevoir le cache.
- Les images sont fournies par la communauté : qualité, droits et exactitude des associations varient.
- Associer un jeu à un identifiant SteamGridDB peut se tromper, notamment pour les éditions et les titres homonymes.

### 3.3 Formats demandés par Z-OS_API

| Format | Ratio | Utilisation | Faisabilité |
|---|---|---|---|
| HERO | 16:9 | bandeau de bibliothèque | Les « heroes » SteamGridDB ne sont pas garantis en 16:9 **[Non vérifié]** : il faut lire leurs dimensions et recadrer si besoin |
| COVER | 1:1 | vignette carrée | Grilles carrées à vérifier **[Non vérifié]** |

Démarche proposée : demander les images avec filtre de dimensions, **vérifier les dimensions réelles** dans la réponse,
puis recadrer et redimensionner localement si aucune image n'a le bon ratio. Le recadrage sera fait par la crate `image`
(licence MIT OU Apache-2.0, à vérifier). Ne jamais accepter une image non vérifiée.

## 4. Mécanisme Steam des raccourcis tiers (référence)

**[Officiel Valve, wiki « Steam Library Shortcuts »]** Les raccourcis non-Steam sont stockés dans
`userdata/<id_utilisateur>/config/shortcuts.vdf`, au format VDF binaire. Champs : `AppName`, `Exe`, `StartDir`, `Icon`,
`ShortcutPath`, `LaunchOptions`, `IsHidden`, `tags`. L'ajout doit se faire Steam fermé.

**[Tiers]** L'identifiant d'un raccourci est dérivé d'un CRC32 de l'exécutable et du nom ; l'URL de lancement est
`steam://rungameid/<identifiant>`. La formule exacte reste à vérifier.

Ce mécanisme ne concerne pas Z-OS_API directement. Z-G OS n'est pas dépendant de Steam : l'intégration Steam serait un
adaptateur séparé, à traiter plus tard.

## 5. Tableau comparatif

| Critère | BoilR | Lutris | SteamGridDB |
|---|---|---|---|
| Rôle | synchronise des jeux vers Steam | gère et lance des jeux Linux | fournit des illustrations communautaires |
| Langage / licence | Rust, MIT OU Apache-2.0 | Python (licence à vérifier) | service web, API avec clé |
| Source d'information | fichiers locaux de chaque lanceur | `pga.db` + YAML + CLI | API REST |
| Identifiant stable | à définir (ticket #386) | `id` de la table `games` | id SteamGridDB, par jeu |
| Lancement | raccourci Steam | `lutris lutris:<slug>` | — |
| Limites | détection fragile (#371), slug ambigu (#386) | format de base non garanti | quotas non lus, qualité variable |

## 6. Mécanismes réutilisables

| Mécanisme | Source | Réutilisation | Licence à vérifier |
|---|---|---|---|
| Lecture de `pga.db` en lecture seule | Ludusavi, lib_game_detector | idée et requête SQL, réécrites | oui |
| Formes de lancement Lutris | documentation officielle, lib_game_detector | commande, réécrite | non nécessaire (commande) |
| Structure des schémas JSON SteamGridDB | SDK tiers | réécrits à partir des réponses réelles | oui |
| Recadrage d'images | crate `image` | dépendance | MIT OU Apache-2.0 (à vérifier) |
| Client HTTP | `reqwest` + `rustls` | dépendance | à vérifier |

**Règle** : aucune ligne de code tierce n'est copiée sans vérification de licence. Les idées et les formats d'entrée sont
réécrits à partir de la documentation et de tests sur des données réelles.

## 7. Fichiers à analyser (sur une installation réelle)

1. `pga.db` : schéma exact (`PRAGMA table_info(games)`), valeurs d'un jeu installé, d'un jeu non installé, d'un jeu en double.
2. `~/.config/lutris/games/*.yml` : structure, présence de l'exécutable et des options.
3. `~/.config/lutris/runners/*.yml` et `system.yml` : héritage des configurations.
4. Sortie de `lutris -l -j` et `lutris -o -j` : comparaison avec la base, pour valider la lecture directe.
5. Réponse de SteamGridDB pour quelques jeux : champs `width`, `height`, `url`, `mime`, `style`, `score`.

## 8. Commandes de lancement

| Lanceur | Commande | Statut |
|---|---|---|
| Lutris (officiel) | `lutris lutris:<slug>` | [Officiel] à tester |
| Lutris (tiers) | `LUTRIS_SKIP_INIT=1 lutris lutris:rungameid/<id>` | [Tiers] à tester |
| Lutris Flatpak | `flatpak run <identifiant Flatpak Lutris> lutris:<slug>` | [Non vérifié] : identifiant à confirmer |

## 9. Fonctionnalités à développer dans Z-OS_API

**GameManager (noyau, indépendant des plateformes)**
- Ajouter `discover()` et `launch()` au trait `GameBackend`. Aujourd'hui, le trait ne permet ni de découvrir ni de lancer.
- Garder la machine d'états actuelle ; un jeu lancé n'est pas un nouvel état.

**LutrisManager (adaptateur)**
- Découverte en lecture seule de `pga.db` (table `games`, colonnes ci-dessus).
- Identifiant interne : `id` de la ligne. Le slug est affiché, le `configpath` est conservé.
- Lancement via `lutris lutris:<slug>`. `prepare`, `uninstall` et `verify` ne sont pas des opérations Z-OS_API pour Lutris :
  Lutris installe et désinstalle lui-même. Ces opérations renvoient une erreur explicite `UnsupportedOperation`, et non
  `NotImplemented`.
- Refus de toute écriture dans `pga.db`.

**GameMetadata (service central, indépendant)**
- Source 1 : les métadonnées déjà présentes dans Lutris (bannières, icônes) quand elles existent.
- Source 2 : SteamGridDB, activé seulement si une clé est configurée.
- Cache local en 0600, avec clé de cache = (source, identifiant externe, format).
- Formats HERO (16:9) et COVER (1:1), vérifiés après téléchargement.
- Taille maximale des fichiers téléchargés, types MIME acceptés, délai de requête.
- La clé SteamGridDB est stockée dans la configuration (0600), jamais journalisée.

**Adaptateurs futurs** : Steam, Heroic, Bottles, Playnite. Chacun implémente le trait backend, sans toucher au noyau.

## 10. Plan d'intégration proposé

Validation à chaque étape : compilation, tests, clippy, formatage, mise à jour de `docs/STATUS.md`. Aucune étape n'est
marquée « faite » sans test.

**Étape 0 — Validation sur une installation réelle (prérequis, hors développement)**
- Installer Lutris sur une machine de test, créer deux jeux, dont un en double.
- Relever le schéma de `pga.db`, les valeurs réelles et les sorties `-l -j`.
- Tester `lutris lutris:<slug>` et la forme `rungameid`.
- Sortie : un fichier de fixtures anonymisé pour les tests.

**Étape 1 — Modèle et trait**
- Ajouter `discover()` et `launch()` au trait `GameBackend`, avec le type `DiscoveredGame`.
- Ajouter `UnsupportedOperation` et le code ACS correspondant. Nouveaux identifiants via le générateur du registre.
- Tests : le backend natif et le backend Lutris (détection seule) compilent et se comportent comme attendu.

**Étape 2 — LutrisManager en lecture seule**
- Lecture de `pga.db` sur une copie en fixture : `rusqlite` en mode lecture seule (licence à vérifier).
- Tests : fixture avec jeu installé, jeu en double (même slug, `id` différents), ligne sans `configpath`.
- Sortie : `discover()` renvoie des jeux identifiés par `id`.

**Étape 3 — Lancement Lutris**
- `launch()` construit la commande sans shell, avec arguments séparés. Le fond est simulé par un exécutable factice dans les tests.
- Test sur l'installation réelle de l'étape 0 : lancement d'un jeu, puis vérification.

**Étape 4 — Opérations ACS de découverte et de lancement**
- Opérations : découverte (lecture), lancement. Niveau `User`. Schémas stricts.
- Tests sur socket réel.

**Étape 5 — GameMetadata : cache et formats locaux**
- Cache, vérification des formats et des dimensions, recadrage local. Sans réseau : sources fictives dans les tests.
- Tests : une image au mauvais ratio est rejetée ; un fichier trop grand est refusé.

**Étape 6 — SteamGridDB**
- Client HTTP minimal (`reqwest`, `rustls`), recherche et téléchargement.
- Tests avec un serveur local simulant l'API ; aucun appel réel en test automatisé.
- Validation manuelle avec une clé réelle, puis mise à jour de `docs/STATUS.md`.

**Étape 7 — Documentation et registre**
- Mise à jour de `acs/registry.tsv`, de `docs/DEPENDENCIES.md` (avec licences vérifiées) et de `docs/SECURITY.md`.

## 11. Questions ouvertes à trancher avant de commencer

1. Acceptez-vous que Z-OS_API **ne gère pas l'installation** des jeux Lutris (Lutris s'en charge) ?
2. Clé interne = `id` de la ligne `games` : validez-vous ce choix, qui dépend d'une base Lutris que nous ne contrôlons pas ?
3. Faut-il une installation Lutris de test dès l'étape 0, ou acceptez-vous de travailler sur des fixtures ?
4. SteamGridDB : clé fournie par l'utilisateur uniquement (recommandé), ou clé partagée par le projet ?
5. Le trait `GameBackend` doit-il devenir asynchrone (réseau, lancement) ? Je propose de le garder synchrone et de
   placer les appels réseau dans le service `GameMetadata`, qui peut être asynchrone à part.
