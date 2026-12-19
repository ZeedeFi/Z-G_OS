# Journal des modifications

## Non publié — Nouveau pack audio (sons UI Steam Deck) et voix unique

- Ancien pack de 32 effets remplacé par les 21 WAV fournis (`crates/zos-ui/assets/audio/`),
  conservés à côté de `bgm_home.flac`. Chaque action a sa variante dédiée dans `Sfx` :
  validation, lancement, retour/annulation, ouverture/fermeture de menu, ouverture/fermeture du
  centre de contrôle, changement d'onglet par clic (`tab_transition_01`) ou par gâchette
  (`bumper_end` / `bumper_end_02`), interrupteurs, curseurs, toast d'installation terminée,
  notification système, bienvenue. Détail complet dans `assets/audio/MANIFEST.md`.
- Les WAV stéréo 44,1 ou 48 kHz sont convertis en mono 48 kHz par `UniformSourceIterator`
  au pré-décodage, puis normalisés une seule fois.
- Câblage spécifique ajouté : `AchievementToast` à la fin d'une installation, `TabNext` /
  `TabPrev` pour les gâchettes d'onglet, `SliderUp` / `SliderDown` pour le tri et les filtres
  de la bibliothèque.
- Les effets jouent sur une **voix unique** (`SfxVoice` dans `audio.rs`) : tout nouveau son coupe
  immédiatement le précédent, comme sur PS3/PS4/PS5. Fini l'empilement des sons de navigation
  lors d'un défilement rapide du carrousel et les résidus qui cassaient la sortie.
- Mixage : musique de fond à **65 %**, effets/navigation/sons système à **80 %**, son de fête
  (bienvenue) à **60 %**. Le mode muet produit un silence net sans vider la file.
- Tests mis à jour : interruption immédiate, muet, mixage, conversion mono 48 kHz et
  pré-décodage des 23 variantes.

## Non publié — Applications, bibliothèque de jeux et menus façon PS5

- La bibliothèque de jeux n'est plus un onglet mais une **application** ouverte depuis une
  tuile « Bibliothèque de jeux » à la fin du carrousel Jeux (`Layer::Library`). Échap la referme
  et rend la main à l'accueil ; lancer un jeu depuis la bibliothèque y revient à la fin du fondu.
- Bibliothèque PS5 : grille 5 colonnes, pilules de filtres (« Votre collection », « Installés »,
  « PC », « Natifs »), tri « Plus récents » / « A → Z » / « Temps de jeu » (touche T ou stick
  droit), tuile sélectionnée agrandie avec badge plateforme, titre, badge « En cours » et
  repères clavier/manette.
- Menu d'options d'un jeu en pop-up PS5 translucide : lancer/fermer, vérifier les mises à jour,
  gérer le contenu (tiroir Lutris), supprimer, informations, notes de propriété
  intellectuelle, version. Un jeu en cours propose « Fermer le jeu » en premier.
- Écran de fermeture « Fermeture du jeu ou de l'application… » (`Layer::Closing`) avec
  vignette, titre et barre de progression (2 s, validable ou annulable), puis retour à la
  bibliothèque.
- Réglages, popover, tiroir Lutris et centre de contrôle restylés en cartes PS5 arrondies
  translucides : lignes en pastille blanche lumineuse, icônes vectorielles et texte sombre.
- Tests ajoutés : ouverture/fermeture de l'application bibliothèque, navigation, filtres, tri,
  options, lancement/fermeture de jeu et écran de fermeture.

## Non publié — Refonte visuelle premium de `zos-ui`

Modification du style uniquement : aucune logique de navigation, d'audio ni d'entrée n'a changé.
Vérifications locales : `cargo fmt --all`, Clippy, les tests de bibliothèque (38 réussis) et
`cargo build -p zos-ui` passent. La validation visuelle à l'écran reste à faire.

### Ajouts
- `zos-ui/src/fonts.rs` : Source Sans 3 (Light, Regular, Semibold, Bold) intégrée au binaire par
  `include_bytes!`. Regular remplace la police proportionnelle d'egui ; les trois autres graisses
  sont des familles nommées (`theme::font_light`, `font_semibold`, `font_bold`).
- `zos-ui/assets/fonts/` : les quatre fichiers `.ttf` et le texte de la licence SIL OFL 1.1.
- `theme.rs` : jetons `ink`, `hairline`, `hairline_lit`, `glass_panel` (ajouts, rien de retiré).

### Modifications visuelles
- Barre supérieure : onglet actif en semi-gras, soulignement dégradé blanc → cyan avec lueur,
  horloge en semi-gras, bouton réglages cerclé d'un liseré.
- Carrousel : titre en semi-gras avec ombre en trois couches ; état d'installation en pastille
  (point lumineux, teinte d'état) ; séparateurs fins à la place des puces ; tuile active avec halo
  coloré diffus, ombre feutrée et ombre de contact (flou natif) au lieu d'anneaux à gradins ;
  tuiles en retrait assombries en dégradé vertical, avec ombre de contact.
- Bouton principal : dégradé blanc nacré → bleu glacé, reflet calculé dans le dégradé (suit la
  pilule sans déborder), halo et ombre de contact. Boutons fantômes avec arête éclairée.
- Verre : panneaux du centre de contrôle (rayon 20, ombre en deux couches, reflet, arête
  éclairée), tiroir Lutris (reflet), toast en capsule avec point d'état cyan.
- Scène : vignettage (pied de page et bord gauche) pour la lisibilité des titres et du dock.
- Démarrage : mot-symbole « Z-G OS » en Light ; veille : horloge en Light.
- Bibliothèque : filtres et noms de jeux en semi-gras, ombre sous chaque carte.

## 0.5.4 — Configuration native Lutris exposée par ACS ; Ubuntu, Debian et leurs dérivés

L'étiquette `v0.5.3` a été créée avant la fusion du bloc 2 : son archive source ne contient ni la
configuration native, ni la prise en charge d'`ID_LIKE`. La version 0.5.4 reprend tout le contenu
annoncé ci-dessous, et son archive source est produite depuis `main`.

### Ajouts
- `OP_LUTRIS_GAME_CONFIG` (`X7SCSMIW`, User, `{F_LUTRIS_ID}`) : lit le fichier natif du jeu
  (`<CONFIG_DIR>/games/<configpath>.yml`) et rend ses sections et clés scalaires sous `F_SECTIONS`.
- `OP_LUTRIS_GAME_CONFIG_SET` (`S2MK5EFQ`, User, `{F_LUTRIS_ID, F_SECTION, F_CONFIG_KEY, F_CONFIG_VALUE?}`) :
  modifie **une seule** clé. Une charge sans `F_CONFIG_VALUE` supprime la clé ; une chaîne vide est
  refusée, donc « supprimer » ne peut pas être confondu avec « écrire vide ».
- `OP_LUTRIS_GAME_RENAME` (`SDHEQWI8`, User, `{F_LUTRIS_ID, F_TITLE}`) : `UPDATE games SET name`.
  `slug`, `configpath` et les fichiers ne changent pas.
- Champs `F_SECTION` (`EBS8YVLN`), `F_CONFIG_KEY` (`GJPGE3U8`), `F_CONFIG_VALUE` (`AXVHAGUW`),
  `F_SECTIONS` (`FDLQ921U`).
- Registre ACS version 10 : 92 identifiants (7 ajouts, aucun identifiant modifié).
- `LutrisDetector::environment` : la couche ACS lit et écrit avec l'environnement exact du détecteur.
- `SystemEnvironment::write_file` synchronise le fichier (`fsync`) avant le `rename` : un arrêt de la
  machine ne peut pas publier un contenu resté dans le cache.
- `SYSTEM_BINARY_DIRS` (`crates/zos-lutris/src/env.rs`) : après le PATH, la détection vérifie
  `/usr/local/bin`, `/usr/bin`, `/usr/games` et `/snap/bin`. Debian et Ubuntu installent le paquet
  officiel dans `/usr/games`, répertoire absent du PATH d'un service systemd : la détection
  répondait `NotInstalled` sur une installation correcte.
- Une installation Snap trouvée hors du PATH est reconnue et refusée avec
  `UnsupportedInstallType { kind: Snap }`, sans requête de paquet.
- README : section Ubuntu (paquet officiel, outils de compilation, session de bureau).

### Garanties
- Toute écriture (`SET`, `RENAME`) est refusée si une instance Lutris du même uid tourne
  (`C_INVALID_STATE`).
- La modification d'une clé conserve les autres clés, les commentaires, l'ordre et les valeurs
  imbriquées ; l'écriture passe par `.tmp`, relecture, puis `rename`.
- Aucun fichier ni aucune ligne de `pga.db` n'est créé : un jeu absent donne `C_NOT_FOUND`, un jeu
  sans `configpath` donne `C_INVALID_STATE`, un fichier absent donne `C_NOT_FOUND`.

### Compatibilité
- Aucun identifiant ACS modifié. Protocole ACS toujours en version 2 ; registre en version 10.
- Ordre de recherche inchangé en pratique : le PATH d'abord, les chemins fixes ensuite. Un binaire
  présent dans le PATH garde la priorité.
- Version du crate 0.5.4.

### Vérifications
- `cargo test --workspace --locked` : 319 tests, 0 échec. `cargo fmt --all -- --check` et
  `cargo clippy --workspace --all-targets -- -D warnings` conformes.
- Non vérifié : aucune installation Lutris réelle n'a été touchée. Les tests utilisent une base
  SQLite synthétique et un environnement simulé ; le catalogue réel des clés de chaque onglet reste
  à relever sur une vraie installation 0.5.23. Ubuntu 26.04 fournit `0.5.22-1`, refusée
  (`UnvalidatedVersion`) tant que le code de cette version n'a pas été relu.

## 0.5.2 — Statistiques des jeux exposées par ACS (étape 6)

### Ajouts
- `OP_GAME_STATS` (`FR9RHYL6`, niveau User, champ requis `F_GAME_ID`) : temps de jeu cumulé (`F_PLAYTIME_SECS`),
  nombre de sessions (`F_SESSIONS`), date du dernier lancement (`F_LAST_LAUNCH_AT`), date de la dernière fin de
  session (`F_LAST_END_AT`) et code de sortie de la dernière session (`F_EXIT_CODE`).
- `GAME_GET` et `GAME_LIST` portent les mêmes champs, avec les mêmes identifiants : une seule opération de lecture
  détaillée et aucune donnée dupliquée entre deux opérations.
- `GameManager::stats` : lecture des statistiques sans appel backend et sans attendre une opération en cours.
- Registre ACS version 9 : 85 identifiants (5 ajouts).

### Compatibilité
- Aucun identifiant existant n'est modifié ; seuls des champs sont ajoutés aux réponses existantes. Protocole ACS
  toujours en version 2 ; les clients actuels continuent de fonctionner.
- Format du registre JSON des jeux inchangé (v3). Aucune donnée utilisateur réécrite par cette version.
- Version du crate 0.5.2 ; `Cargo.lock` mis à jour (versions internes seulement).

### Vérifications
- `cargo test --workspace --locked` : 280 tests, 0 échec. Clippy `-D warnings` et `cargo fmt --all -- --check` conformes.
- Non vérifié : aucune installation Lutris réelle n'a été touchée ; les tests utilisent des sockets Unix et des
  fichiers temporaires.

## 0.5.1 — Registre JSON durable des jeux (étape 5)

### Ajouts
- Format de bibliothèque **v3** : chaque jeu porte `stats` (`playtime_secs`, `sessions`, `last_launch_at`,
  `last_end_at`, `last_exit_code`). Les champs sont facultatifs dans le fichier et valent `0` ou `None` à la
  migration : aucune valeur n'est inventée.
- Marqueur de fichier `"kind": "z-games-library"`, écrit depuis la v3 et vérifié à la lecture. Un fichier d'un autre
  type (par exemple portant un marqueur de registre ACS) est refusé au lieu d'être interprété comme une bibliothèque.
- Migration explicite v1 -> v3 et v2 -> v3, sans perte : identifiants Z-G, `backend`, `backend_ref`, état et
  `revision` sont conservés tels quels. Le fichier est réécrit au format courant dès la première ouverture ; si
  l'écriture échoue, la mémoire reste migrée et la prochaine écriture réussie réécrit le fichier.
- Validation stricte des données à la lecture **et** à l'écriture : identifiant, titre, nom de backend (1 à 16
  caractères, minuscules, chiffres, tirets), référence de backend (1 à 128 caractères, sans caractère de contrôle),
  message d'erreur borné, cohérence des statistiques (temps de jeu <= 100 ans, fin >= lancement, pas de session
  sans lancement). Un fichier qui viole une règle est refusé et jamais réécrit.
- Comptabilisation réelle : un lancement réussi enregistre la session et sa date ; la première observation d'une fin
  de session ajoute le temps de jeu et le code de sortie. Une session n'est jamais comptée deux fois.
- Nouvelle erreur `GameError::InvalidRef` (`C_BAD_REQUEST`) pour une référence de backend invalide.

### Compatibilité
- Protocole ACS inchangé (version 2). Registre des opérations inchangé (version 8, 80 identifiants). Aucune opération
  ni champ ACS ajouté : les nouvelles métadonnées sont persistées, pas encore exposées par le protocole.
- Les fichiers v1 et v2 restent lisibles. Un fichier portant une version inconnue ou un contenu corrompu est refusé
  comme avant, sans réécriture.
- Version du crate 0.5.1 ; `Cargo.lock` mis à jour (versions internes seulement).

### Vérifications
- `cargo test --workspace --locked` : 273 tests, 0 échec. Clippy `-D warnings` et `cargo fmt --all -- --check` conformes.
- Non vérifié : aucune installation Lutris réelle n'a été touchée ; les tests utilisent des fichiers et des backends
  factices.

## 0.5.0 — Supervisabilité réelle d'un jeu Lutris (étape 4)

### Ajouts
- `zos-lutris::procs` : lecture seule de `/proc` (racine paramétrable). `ProcTable` donne `status`, `cmdline` et
  `environ`, filtre par uid, détecte une instance Lutris déjà lancée, retrouve l'ancre `LUTRIS_GAME_UUID` dans la
  descendance d'un PID et lit le code de retour écrit par Lutris. Les formes d'ancre hostiles sont refusées.
- `zos-lutris::process::LutrisProcess` : implémentation de `LaunchedProcess` qui lance l'enfant dans son propre
  groupe (`process_group(0)`), résout l'ancre pendant le démarrage (toutes les 200 ms), maintient l'état « en cours »
  tant qu'un processus du même uid porte l'ancre, lit le code de retour dans `<tmpdir>/lutris-<uuid>`, et signale le
  groupe et les porteurs de l'ancre (SIGTERM, puis SIGKILL). Sans ancre, repli documenté sur le PID enfant.
- Backend Lutris : refus explicite du lancement quand une instance Lutris tourne déjà pour le même uid (la commande
  serait transmise par le bus de session et le jeu deviendrait invisible).
- `zos-lutris` dépend désormais de `zos-games` (trait `LaunchedProcess`) et de `nix` (signaux).

### Compatibilité
- Protocole ACS inchangé (version 2). Registre inchangé (version 8, 80 identifiants). Aucune opération ni champ ajouté.
- Nouveau refus possible au lancement : `C_BACKEND_ERROR` avec le message « une instance Lutris tourne déjà ».
- Version du crate 0.5.0 ; `Cargo.lock` mis à jour (versions internes seulement).

### Vérifications
- `cargo test --workspace --locked` : 258 tests, 0 échec. Clippy `-D warnings` et `cargo fmt --all -- --check` conformes.
- Non vérifié : Lutris réel, instance Gtk réelle et bus de session, Wine/Proton, affichage.

## 0.4.3 — Lancement et supervision des processus (étape 3)

### Ajouts
- `zos-games::session` : trait `LaunchedProcess` (`pid`, `try_wait`, `terminate`, `kill`) et `SystemProcess` réel.
  stdin, stdout et stderr fermés ; signal envoyé uniquement au PID enfant.
- `zos-games::supervisor` : un thread par jeu, interrogation toutes les 20 ms, états `not_running`, `running`,
  `stopping`, `exited`, `failed`, SIGTERM puis SIGKILL après 5 s, code de sortie (signal -> 128).
- `GameManager::launch`, `run_status`, `stop` ; second lancement du même jeu refusé (`Busy`) ; `stop` idempotent.
- `zos-lutris::launcher` : validation stricte de l'identifiant, URI `lutris:rungameid/<id>`, environnement
  reconstruit (`env_clear` + liste blanche, PATH fixe), contrôle du binaire.
- Backend Lutris : `verify` lit désormais l'état réel (`NotInstalled`, base absente ou inconnue) et `launch`
  refuse un jeu absent.
- `verify` accepté depuis l'état `registered` (lecture seule) : un jeu installé par un outil externe peut être repris.
- Opérations ACS `OP_GAME_LAUNCH` (`ZOEUDAAD`), `OP_GAME_RUN_STATUS` (`ODOERVGX`), `OP_GAME_STOP` (`Y5QNKXC2`)
  et champs `F_RUN_STATE` (`MBL7W0JQ`), `F_STARTED_AT` (`TSST9GVG`), `F_EXIT_CODE` (`D47ROUWF`).
- Registre version 8 : 80 identifiants.
- `docs/LUTRIS_SUPERVISION.md` : analyse du détachement du processus Lutris (non implémenté).

### Compatibilité
- Protocole ACS inchangé (version 2). Aucune opération existante modifiée ; seules des opérations sont ajoutées.
- Machine d'états : `registered -> installed` par `verify` devient autorisé. Aucune transition retirée.
- Version du crate 0.4.3 ; `Cargo.lock` mis à jour (version des crates internes seulement).

### Vérifications
- `cargo test --workspace --locked` : 246 tests, 0 échec. Clippy `-D warnings` et `cargo fmt --all -- --check` conformes.
- Non vérifié : Lutris réel, instance Lutris déjà lancée, Wine/Proton, affichage. Voir `docs/LUTRIS_SUPERVISION.md`.

## 0.4.2 — Découverte des jeux Lutris (lecture seule)

### Ajouts
- `zos-lutris::discovery` : lecture de `pga.db` en mode `SQLITE_OPEN_READ_ONLY`, délai d'attente de 1,5 s.
  Résolution du chemin : `XDG_DATA_HOME/lutris/pga.db`, `HOME/.local/share/lutris/pga.db`, puis surcharge absolue
  `pga_path` de `~/.config/lutris/lutris.conf`. Un chemin relatif est ignoré.
- Vérification du schéma (`PRAGMA table_info(games)`) avant lecture : `SchemaUnknown` liste les colonnes requises
  absentes (`id`, `name`, `installed`, `configpath`). `slug`, `runner`, `platform`, `directory` sont facultatifs.
- États `DatabaseMissing`, `DatabaseLocked`, `SchemaUnknown` réellement produits (aucune réparation).
- Installation effective reproduite : `installed = 1` ET `configpath` non vide, comme `Game.is_installed` de Lutris.
- Opération ACS `OP_LUTRIS_GAMES` (User, sans paramètre) : liste les jeux avec `F_LUTRIS_ID`, `F_TITLE`,
  `F_BACKEND_REF` (slug, affichage seulement), `F_RUNNER`, `F_INSTALLED`, `F_CONFIG_PATH`, `F_LOCATION`.
  Refus `C_BACKEND_ERROR` si la détection n'est pas `Available` ou si la base est absente, verrouillée ou inconnue.
- Registre version 7 : 74 identifiants. Nouvelles clés `OP_LUTRIS_GAMES`, `F_LUTRIS_ID`, `F_RUNNER`, `F_CONFIG_PATH`.
- Dépendance `rusqlite` 0.32.1 (feature `bundled`), lecture seule uniquement ; SQLite compilé depuis la source.

### Corrections
- `runner::tests::executable_de_confiance_resolu` supposait une exécution en root : il vérifie maintenant la règle
  de propriétaire dans les deux cas. Aucune assertion de sécurité n'est affaiblie.
- `Environment` expose `var` et `read_file` (implémentations par défaut vides), isolant toute lecture d'environnement.

### Compatibilité
- Protocole ACS inchangé (version 2), ajout d'opération et de champs seulement. Aucune opération modifiée.
- `Cargo.lock` mis à jour (nouvelle dépendance). Aucune écriture dans `pga.db`, aucun lancement de Lutris.

### Vérifications
- `cargo test --workspace --locked` : 223 tests, 0 échec. `cargo clippy --workspace --all-targets --locked` :
  aucun avertissement. `cargo fmt --all -- --check` : conforme.
- Non vérifié : comportement sur une installation Lutris réelle (Lutris n'est pas installé ici) ; schéma 0.5.23.
- Limites : versions 0.5.23 non validées (Arch, Fedora) restent refusées par `UnvalidatedVersion` ; `id` peut être
  réutilisé par SQLite après suppression ; le lancement n'est pas implémenté.

## Non publié — Fiabilisation de GameManager (étape 2)

### Ajouts
- États persistés `Preparing` et `Uninstalling` : intentions écrites AVANT tout appel backend.
  Une désinstallation dont l'intention ne peut pas être écrite ne supprime rien.
- Format de bibliothèque v2 : chaque jeu porte un `revision`. Lecture de la v1 avec migration en mémoire
  (revision = 0), réécriture en v2 à la première écriture. Version inconnue ou fichier corrompu : refus, sans réécriture.
- Trait interne `LibraryStorage` (et `JsonStorage`, implémentation réelle). Ce n'est pas une boutique de jeux :
  c'est le point d'écriture du fichier JSON, remplaçable par une version simulée pour tester les pannes.
- Marqueur d'opération par jeu (garde RAII, libéré même après panique) : une seconde opération sur le même jeu
  reçoit `Busy`. Deux jeux différents s'exécutent en parallèle.
- Réconciliation des états transitoires à l'ouverture et avant toute opération, à partir de l'état réel observé
  (`GameBackend::observe`, méthode optionnelle). Aucune suppression pour « rattraper » un état incertain.
- Erreurs `Busy`, `Combined` (erreur de backend ET de persistance, toutes deux conservées), `StateUnsaved`
  (backend réussi, état non enregistré).

### Corrections
- Le verrou n'est jamais tenu pendant un appel backend. Les lectures ne sont plus bloquées par une opération lente.
- Désinstallation interrompue : l'état n'est plus perdu (plus d'état `Installed` pour un contenu supprimé).

### Compatibilité
- Protocole ACS inchangé. Aucun code d'erreur ajouté : `Busy` et `InvalidState` -> `C_INVALID_STATE` ;
  `Combined` -> `C_BACKEND_ERROR` ; `StateUnsaved` -> `C_INTERNAL`.
- API interne `zos-games` : nouveaux variants `GameError` et `GameState`, champ `Game::revision`,
  méthode `GameBackend::observe` (par défaut non observable). Crate interne, non publié.
- Version du crate inchangée (0.4.1) : ces changements restent à valider.

## 0.4.1 — Corrections post-audit (étape 1)

### Corrections
- Suppression de la double détection Lutris : `zos-games` ne contient plus aucun code Lutris (`LutrisBackend` retiré).
  L'adaptateur `LutrisGameBackend` vit dans `zos-modules` et ne s'appuie que sur `zos-lutris`.
  Une seule source de vérité pour la détection.
- Désynchronisation de `GameManager` : chaque opération modifie une copie de la bibliothèque, la persiste, puis ne
  remplace la mémoire qu'après succès. En cas d'échec d'écriture, la mémoire reste identique au disque.
  Effets de bord des backends non annulés (pas de suppression automatique de fichiers utilisateur).

### Tests
- 6 tests de désynchronisation (`crates/zos-games/tests/manager.rs`), qui échouaient avant correction.
- 3 tests de l'adaptateur Lutris (`crates/zos-modules/src/lutris.rs`).
- Suite : 182 tests, 0 échec. `Cargo.lock` inchangé.

### Compatibilité
- Protocole ACS inchangé (version 2). Aucune opération ajoutée ou retirée.
- API interne : `zos_games::LutrisBackend` supprimé (crate interne, non publiée).

## Intégration Lutris, étape 1 (LutrisDetector)

### Ajouts
- Crate `zos-lutris` (sans dépendance externe) : détection de l'installation Lutris de paquet système
  (Debian, Ubuntu, Arch, Fedora). Flatpak, Snap, `lutris-git` et exécutables sans propriétaire sont refusés.
- Opération ACS `OP_LUTRIS_STATUS` (niveau User) et 9 nouveaux identifiants (champs `F_LUTRIS_STATE`,
  `F_INSTALL_KIND`, `F_DISTRIBUTION`, `F_PACKAGE_MANAGER`, `F_PACKAGE_NAME`, `F_PACKAGE_VERSION`,
  `F_UPSTREAM_VERSION`, `F_BINARY_PATH` et l'opération).
- Registre version 6 : 70 identifiants.

### Corrections de la vérification de la 0.4.1
- Limite de sortie de 64 KiB appliquée à stdout ET stderr, séparément (avant : seul stdout était contrôlé).
- Résolution des programmes dans les répertoires de confiance `/usr/sbin`, `/usr/bin`, `/sbin`, `/bin` : le PATH
  hérité n'est plus lu. Contrôle du propriétaire, des permissions et des liens. PATH de l'enfant fixé.
- `RunError::UntrustedExecutable` ajouté (interprété comme `QueryFailed` par la détection).
- Harmonisation des versions : workspace, README, documentation et changelog sur 0.4.1.

### Compatibilité
- Aucune opération existante modifiée. Le protocole reste en version 2 (ajout uniquement).

## 0.4.0 — Infrastructure robuste et GameManager

### Ajouts
- `zos-games` : bibliothèque de jeux, machine d'états (`registered`, `prepared`, `installed`, `failed`),
  bibliothèque persistée (JSON, 0600, écriture atomique), backend natif confiné, backend Lutris (détection seulement).
- Opérations ACS : `OP_GAME_ADD`, `OP_GAME_REMOVE`, `OP_GAME_GET`, `OP_GAME_LIST`, `OP_GAME_PREPARE`,
  `OP_GAME_VERIFY`, `OP_GAME_UNINSTALL`.
- Trousseau PSK avec rotation (`zos-api keys rotate`) et révocation (`zos-api keys revoke`).
- Limites de connexions, délais de handshake, d'inactivité et de durée de session.
- Journalisation `tracing`.
- Fuzzing par propriétés (proptest).
- Cache à durée limitée pour ProcessList ; filtrage des pseudo-systèmes de fichiers pour StorageList.
- Source unique du registre (`acs/registry.tsv`) et générateur (`acs/gen_registry.py`).

### Changements incompatibles
- Protocole ACS version **2** : HELLO exige `F_KEYID` ; transcription `zos-api handshake v2`.
  Les clients v0.3 sont refusés.
- Option `--keyfile` remplacée par `--keyring` (fichier JSON au lieu d'une clé brute).
- Registre version **5** : 61 identifiants.
- `default_dispatcher` prend désormais une `ModuleConfig`.

### Corrections
- Version alignée sur 0.4.0 dans Cargo.toml et la documentation.
- Ordre de vérification : version contrôlée avant les autres champs.
- Sortie stdout sans panique sur tube fermé ; journal sans codes ANSI hors terminal.
- Répertoire de données créé avant la première écriture de la bibliothèque.

## 0.3.0
- Transport Unix, handshake X25519 + HMAC, canal ChaCha20-Poly1305, SystemMonitor en arrière-plan,
  validation de schémas, modules Ping, SystemSnapshot, ProcessList, StorageList.
