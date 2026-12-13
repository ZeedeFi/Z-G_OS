# Audit de l'intégration Lutris 0.5.23

Statut : **audit seul**. Aucun code de l'intégration n'est modifié par ce document, hormis les
corrections de l'étape 1 (résolution des chemins, fichier de code de retour).

Date : 2026-12-12.

## 1. Objet, périmètre et méthode

Objet : définir techniquement ce que Z-G OS doit faire pour garder **Lutris 0.5.23 comme moteur
principal** : découvrir les jeux, lire et modifier leurs configurations natives, lancer et arrêter
les jeux, gérer Game Info / Game Options / Runner Options / System Options / Advanced / Scripts,
renommer un jeu, récupérer illustrations et métadonnées, et permettre un usage complet à la manette.

Périmètre : la couche `zos-lutris`, `zos-modules/src/lutris.rs`, le modèle `zos-games` et le registre
`acs/registry.tsv`. L'interface graphique n'est pas dans le périmètre.

Méthode : lecture du code source de Lutris, étiquette `v0.5.23` du dépôt `lutris/lutris`, et lecture
de notre code. Aucune exécution de Lutris.

Niveaux de preuve utilisés dans tout le document :

| Niveau | Signification |
|---|---|
| **Lu** | Constaté dans le code source de Lutris 0.5.23 ou dans notre dépôt |
| **Déduit** | Conséquence logique du code lu, non exécutée |
| **À tester** | Nécessite une installation Lutris réelle, absente de l'environnement de développement |

Limite générale : **Lutris est absent de l'environnement**. Aucun test réel n'a été fait. Les
affirmations ci-dessous ne valent que par la lecture du code.

## 2. Faits Lutris 0.5.23

### 2.1 Chemins

- `CONFIG_DIR` : `$XDG_CONFIG_HOME/lutris` (`~/.config/lutris` par défaut) **si ce dossier existe
  déjà** ; sinon `$XDG_DATA_HOME/lutris` (`~/.local/share/lutris`). Le test d'existence porte sur le
  dossier, pas sur un fichier. **Lu**
- `pga.db` : `$XDG_DATA_HOME/lutris/pga.db`, sauf surcharge `pga_path` dans la section `[lutris]` de
  `lutris.conf`. **Lu**
- Fichier de configuration d'un jeu : `<CONFIG_DIR>/games/<configpath>.yml`. **Lu**
- Aucune variable `LUTRIS_CONFIG_DIR` n'existe. **Lu**

Conséquence pour nous : ignorer le repli `config` → `data` fait écrire nos futurs fichiers YAML et
lire `lutris.conf` au mauvais endroit sur une installation neuve.

### 2.2 Base `pga.db`

- SQLite, table `games`. Identité stable : `games.id`.
- Colonnes utiles : `id`, `name`, `sortname`, `slug`, `runner`, `platform`, `directory`, `installed`,
  `configpath`, `playtime`, `lastplayed`, `has_custom_banner`, `has_custom_icon`,
  `has_custom_coverart_big`, `service`, `service_id`.
- Pas de colonne `hidden` : la catégorie `.hidden` passe par `categories` / `games_categories`. **Lu**
- `installed` seul ne suffit pas : `Game.is_installed` exige aussi un `configpath` non vide. **Lu**
- `playtime` est exprimé en **heures** (flottant), `lastplayed` en **secondes** epoch. **Lu**
- Un jeu peut être lancé sans installation : `lutris:rungameid/<id>` couvre les deux cas.

### 2.3 Fichier YAML d'un jeu

- Trois sections au plus : `game:`, `system:`, `<runner>:` (ex. `wine:`). **Lu**
- `configpath` vaut `<slug>-<epoch>` ; le nom de fichier est `<configpath>.yml`.
- Lecture : `yaml.safe_load`. Écriture : `yaml.safe_dump` avec clés triées, puis remplacement du
  fichier via `.tmp` + `rename`. **Lu**
- Aucune inclusion (`include:`) entre fichiers. **Lu**
- Les clés inconnues de Lutris sont conservées telles quelles : il ne filtre pas à l'écriture. **Lu**

Conséquence : notre écriture doit être **une modification de clé**, pas une réécriture depuis un
modèle. Sinon nous perdons les clés que nous ne modélisons pas.

### 2.4 Absence d'API d'écriture

- Pas de CLI d'écriture, pas de D-Bus de contrôle, pas de MPRIS, pas de démon. **Lu**
- Lecture seule disponible : `lutris -l`, `lutris -l -j` (sans `configpath`), `--export`, `-b`.
- Lancement : `lutris:rungameid/<id>`.
- Arrêt : Lutris n'expose rien. Il faut passer par `/proc` (ancre `LUTRIS_GAME_UUID`) et des signaux.

Conclusion : **l'écriture passe obligatoirement par le disque**, donc par nous.

### 2.5 Lancement et code de retour

- `MonitoredCommand.get_environment` ajoute `LUTRIS_GAME_UUID` (uuid4) à l'environnement du jeu.
  Tous les descendants en héritent. **Lu**
- 0.5.23 pose aussi `LUTRIS_RETURN_CODE_FILE` = `$TMPDIR/return-code-<uuid>` et le jeu y écrit son
  code de retour. **Lu**
- 0.5.14 utilisait `<temp>/lutris-<uuid>` : c'est l'ancien nom, gardé ici comme repli documenté.
- Lutris efface le fichier après l'avoir lu : son absence n'est pas une erreur. **Lu**

### 2.6 Illustrations et métadonnées

- Le cache d'illustrations et la base `pga.db` ne stockent pas les images : Lutris les télécharge
  depuis les fournisseurs déclarés dans le service de métadonnées. **Lu**
- `has_custom_banner`, `has_custom_icon`, `has_custom_coverart_big` indiquent une image personnelle
  posée par l'utilisateur. **Lu**
- Aucun point d'entrée public pour demander « récupère l'illustration de ce jeu » sans passer par
  l'interface. **Lu**

Conséquence : la récupération d'illustrations par Z-G OS se fait soit par nos propres requêtes aux
fournisseurs, soit par un appel à l'interface Lutris. Le choix est une décision d'étape ultérieure.

## 3. État de notre code

| Élément | État | Preuve |
|---|---|---|
| Détection du paquet officiel | fait, Debian/Ubuntu/Arch/Fedora | `detector.rs` |
| Refus Flatpak, Snap, `lutris-git`, distribution inconnue | fait | `detector.rs` |
| Lecture `pga.db` en `SQLITE_OPEN_READ_ONLY` | fait | `discovery.rs` |
| Refus si une instance Lutris tourne | fait | `zos-modules/src/lutris.rs` |
| Suivi du jeu par ancre `LUTRIS_GAME_UUID` | fait, testé avec des scripts factices | `process.rs` |
| Résolution des chemins Lutris | fait : `config` → `data` et `pga_path` | `discovery.rs` |
| Code de retour | fait : chemin annoncé, puis `return-code-<uuid>`, puis `lutris-<uuid>` | `procs.rs` |
| Liste des versions validées | fait : `0.5.14` et `0.5.23` | `version.rs` |
| Lecture des fichiers YAML de jeu | fait : sections et scalaires | `config.rs` |
| Écriture d'une clé YAML | fait : atomique, refuse si Lutris tourne | `config.rs` |
| Renommage d'un jeu | fait : `UPDATE games SET name` | `discovery.rs` |
| Illustrations et métadonnées | partiel : drapeaux `has_custom_*` lus, images non résolues | `discovery.rs` |
| Commandes d'installation / désinstallation | fait : argumentaire préparé, jamais exécuté | `packages.rs` |
| Lancement | fait | `zos-modules/src/lutris.rs` |
| Désinstallation | `NotImplemented` | `zos-modules/src/lutris.rs` |

Base de référence : v0.5.2, 280 tests, `fmt` et `clippy -D warnings` verts.

## 4. Écarts et risques, classés

1. **Version refusée** — `VALIDATED_UPSTREAM_VERSIONS = ["0.5.14"]` : 0.5.23 donnait
   `UnvalidatedVersion`. *Lu.* Corrigé : `0.5.23` est acceptée.
2. **Repli des chemins absent** — décrit en 2.1. *Lu.* Corrigé à l'étape 1.
3. **Code de retour au mauvais chemin** — 0.5.23 écrit `$TMPDIR/return-code-<uuid>`. Lire
   `/tmp/lutris-<uuid>` rate le code et retombe sur le code du lanceur, qui n'est pas celui du jeu.
   *Lu.* Corrigé à l'étape 1.
4. **`TMPDIR` divergent** — nous passons `std::env::temp_dir()` de notre processus, mais `TMPDIR`
   n'est pas transmis au jeu (liste blanche de `launcher.rs`). Lutris écrit donc dans `/tmp` quand
   nous lisons `$TMPDIR`. Mitigation : lire le chemin exact dans `LUTRIS_RETURN_CODE_FILE` du
   processus ancré. *Déduit.* Fait à l'étape 1.
5. **Doublons de données** — `zos-games::Game` garde `title` (copie de `games.name`) et
   `GameStats` (copie de `playtime` / `lastplayed`). Risque de divergence avec Lutris.
   *Lu.* Décision à l'étape 3, pas dans cet audit.
6. **Écriture sans verrou** — modifier un YAML pendant que Lutris tourne peut être écrasé par la
   prochaine sauvegarde de Lutris. Règle à appliquer : refuser toute écriture si un processus Lutris
   du même uid tourne. *Déduit.*
7. **Écriture non atomique** — réécrire tout le YAML depuis un modèle perd les clés inconnues.
   Règle : lire, modifier une clé, réécrire, comparer l'empreinte avant `rename`. *Déduit.*
8. **Renommage** — seul cas qui touche `pga.db` : `UPDATE games SET name = ?1 WHERE id = ?2`. `slug`
   et `configpath` ne changent pas, donc aucun fichier n'est renommé. *Déduit du code de Lutris.*
9. **`playtime` en heures** — confondre avec des secondes fausse l'affichage d'un facteur 3600.
   *Lu.*
10. **Pas de `hidden` en colonne** — utiliser `categories` / `games_categories`, pas une colonne
    inventée. *Lu.*

## 5. Architecture recommandée

Aucune nouvelle abstraction de stockage. Règle : **Lutris reste la source de vérité**.

- `zos-lutris` reste la seule couche qui touche au disque de Lutris : chemins, `pga.db`, YAML.
- `zos-games` garde l'état d'exécution (machine d'états, sessions). Il ne duplique pas les données
  de Lutris : `title` et les compteurs viennent de la lecture Lutris à chaque chargement.
- `zos-modules/src/lutris.rs` expose les opérations au registre ACS. Les noms de clés exposés sont
  ceux de Lutris (`game:`, `system:`, `wine:`), pas des noms traduits.
- Aucune base Z-G OS ne copie `games.name`, `playtime` ou `lastplayed`.

## 6. Correspondance onglets Lutris → opérations ACS

Identifiants existants : `OP_LUTRIS_STATUS` (`K2NTOPOF`), `OP_LUTRIS_GAMES` (`CBOPEEZ8`),
`F_CONFIG_PATH` (`TXTD4HTT`). Les nouveaux identifiants seront attribués à l'étape qui les
implémente ; le format du registre JSON ne change pas.

| Onglet Lutris | Clés concernées | Opération proposée | État |
|---|---|---|---|
| Game Info | `game:name`, `game:slug`, `game:year`, `game:runner`, `game:directory` | `OP_LUTRIS_GAME_CONFIG` / `OP_LUTRIS_GAME_CONFIG_SET` (générique) | générique fait |
| Game Options | `game:exe`, `game:args`, `game:working_dir`, `game:prefix`, `game:arch` | idem | générique fait |
| Runner Options | `<runner>:*` | idem | générique fait |
| System Options | `system:*` | idem | générique fait |
| Advanced | `game:limit_fps`, `game:reset_desktop`, `game:disable_compositor`, `system:env` | idem | générique fait |
| Scripts | `game:prelaunch_command`, `game:postexit_command`, `game:prelaunch_wait` | idem | générique fait |
| (renommage) | `games.name` | `OP_LUTRIS_GAME_RENAME` (`SDHEQWI8`) | fait |
| (illustrations) | fournisseurs de métadonnées | `OP_LUTRIS_GAME_ART` | à faire |

Règle commune : une opération `SET` modifie **une seule clé**, refuse un nom de clé inconnu et
refuse si une instance Lutris tourne.

Choix d'implémentation (étape 10) : une seule paire d'opérations génériques
`OP_LUTRIS_GAME_CONFIG` (`X7SCSMIW`) et `OP_LUTRIS_GAME_CONFIG_SET` (`S2MK5EFQ`) remplace les paires
par onglet. Les noms de section et de clé sont ceux de Lutris, validés (minuscules, chiffres, `_`, `-`)
et limités en longueur. Un jeu sans `configpath`, un fichier absent ou un nom refusé donnent une erreur
explicite, jamais une écriture partielle. La liste fermée des clés de chaque onglet n'est pas figée :
elle dépend de la version et du runner, et sera documentée après relevé sur une installation réelle.

## 7. Mécanismes de lecture et d'écriture

Lecture :

1. résoudre `CONFIG_DIR` et `pga.db` (section 2.1) ;
2. lire `pga.db` en lecture seule (déjà fait) ;
3. construire `<CONFIG_DIR>/games/<configpath>.yml` ;
4. lire le YAML, garder les trois sections, ne rien normaliser.

Écriture d'une clé :

1. refuser si un processus `lutris` du même uid tourne ;
2. relire le YAML et vérifier qu'il est lisible ;
3. changer la valeur d'une seule clé, dans sa section, en conservant toutes les autres ;
4. écrire `<fichier>.tmp`, relire l'empreinte, puis `rename` ;
5. si une étape échoue : ne rien remplacer.

Arrêt d'un jeu : signal au groupe de processus et à tous les processus portant l'ancre (déjà fait).

## 8. Limites connues

- Aucune validation possible ici : pas de Lutris, pas de bus de session, pas d'affichage.
- Le catalogue exact des clés YAML doit être relevé sur une vraie installation 0.5.23 avant d'être
  figé. Tant qu'il n'est pas relevé, nous ne promettons que les clés listées en section 6.
- Le format des valeurs (booléens `true`/`false`, listes, chaînes vides) doit être vérifié sur un
  fichier réel.
- La récupération d'illustrations dépend de fournisseurs externes ; la panne d'un fournisseur n'est
  pas une erreur de notre intégration.

## 9. Plan

| Étape | Contenu | Critère de validation |
|---|---|---|
| 0 | Enregistrer cet audit | fichier présent, aucune donnée supprimée |
| 1 | Chemins conformes à 0.5.23 et code de retour via `LUTRIS_RETURN_CODE_FILE` | **fait** : tests unitaires verts, `fmt`, `clippy` |
| 2 | Accepter 0.5.23 dans `version.rs` | **fait** : détection 0.5.23 `Available` (Arch et Fedora) |
| 3 | Trancher les doublons `title` / `stats` pour `backend = "lutris"` | aucune donnée Lutris copiée |
| 4 | Lecture d'un fichier YAML de jeu | **fait** : sections et scalaires, contenu conservé |
| 5 | Catalogue des clés par onglet | table de clés, source citée |
| 6 | Écriture d'une seule clé | **fait** : temporaire, relecture, `rename` |
| 7 | Refus d'écriture si Lutris tourne | **fait** : `config::refuse_if_lutris_runs` |
| 8 | Renommage (`games.name`) | **fait** : base inchangée ailleurs, `slug` et `configpath` stables |
| 9 | Illustrations et métadonnées | partiel : drapeaux lus, résolution des images à faire |
| 10 | Opérations ACS et manette / clavier virtuel | chaque opération a un identifiant |
| 11 | Validation sur installation réelle | relevé des écarts, correction |

## 10. Prochaine étape

Étapes 1, 2, 4, 6, 7 et 8 : faites dans `zos-lutris` (voir le tableau de la section 9).

Reste à faire, dans cet ordre :

1. étape 10 : exposer les opérations ACS (Game Info, Game Options, Runner Options, System Options,
   Advanced, renommage, illustrations) et leur table de clés ;
2. étape 3 : trancher les doublons `title` / `stats` côté `zos-games` ;
3. étape 9 : résoudre les chemins réels des illustrations (dossier `coverart`) ;
4. étape 11 : relever les clés réelles sur une installation 0.5.23 et corriger les écarts.

Limite inchangée : aucun test sur un Lutris réel n'est possible dans cet environnement.
