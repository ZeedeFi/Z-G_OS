# Registre ACS — Version 11

Source unique : `acs/registry.tsv`. Ce document et `crates/zos-acs/src/registry.rs` sont générés par `acs/gen_registry.py`. Règles : 8 caractères A-Z et 0-9, signification fixe, jamais réutilisés après retrait.

## Opérations

| Nom | Identifiant | Niveau | Description |
|---|---|---|---|
| OP_PING | H996SCUJ | Public | Test de vie |
| OP_SYSTEM_SNAPSHOT | KT736EDM | Public | Dernier instantané CPU, mémoire, uptime (sans attente) |
| OP_HANDSHAKE_HELLO | PVC4LRBB | Transport | Premier message du handshake (identifiant de clé, clé publique, nonce) |
| OP_HANDSHAKE_AUTH | A6PH959Z | Transport | Second message du handshake (MAC client) |
| OP_PROCESS_LIST | KGE9DTQF | User | Processus les plus gourmands en mémoire |
| OP_STORAGE_LIST | HVW0N58L | Public | Systèmes de fichiers réels montés (lecture seule) |
| OP_GAME_ADD | G53MGCU2 | User | Ajouter un jeu à la bibliothèque |
| OP_GAME_REMOVE | SD6G386X | User | Retirer un jeu non installé de la bibliothèque |
| OP_GAME_GET | QPWXHIUL | User | Obtenir les informations et l'emplacement d'un jeu |
| OP_GAME_LIST | XVBD81FZ | User | Lister les jeux de la bibliothèque |
| OP_GAME_PREPARE | L1UPXEVT | User | Préparer l'installation d'un jeu |
| OP_GAME_VERIFY | HDHTFYJQ | User | Vérifier l'installation d'un jeu et synchroniser son état |
| OP_GAME_UNINSTALL | Y4DZW42U | User | Désinstaller un jeu |
| OP_LUTRIS_STATUS | K2NTOPOF | User | État de détection de l'installation Lutris (paquet système, version, distribution) |
| OP_LUTRIS_GAMES | CBOPEEZ8 | User | Lister les jeux Lutris lus dans pga.db (lecture seule) |
| OP_GAME_LAUNCH | ZOEUDAAD | User | Lancer un jeu installé et superviser son processus |
| OP_GAME_RUN_STATUS | ODOERVGX | User | État du processus d'un jeu (sans attente) |
| OP_GAME_STOP | Y5QNKXC2 | User | Arrêt propre du processus d'un jeu |
| OP_GAME_STATS | FR9RHYL6 | User | Lire les statistiques durables d'un jeu |
| OP_LUTRIS_GAME_CONFIG | X7SCSMIW | User | Lire la configuration native d'un jeu Lutris (sections et clés, lecture seule) |
| OP_LUTRIS_GAME_CONFIG_SET | S2MK5EFQ | User | Modifier ou supprimer une clé de la configuration native d'un jeu Lutris |
| OP_LUTRIS_GAME_RENAME | SDHEQWI8 | User | Renommer un jeu Lutris (colonne games.name) |
| OP_LUTRIS_INVENTORY | Z1BTRU74 | User | Inventaire Lutris : chemins, runners, runtimes, dependances (lecture seule) |
| OP_LUTRIS_GAME_DETAILS | XUWETROL | User | Details complets d un jeu Lutris (colonnes, categories, illustrations, configuration) |

## Champs

| Nom | Identifiant | Description |
|---|---|---|
| F_VERSION | T1NYFR0Y | Version du protocole (enveloppe) |
| F_OP | ZBSJNPVA | Identifiant d'opération (requête) |
| F_REQUEST_ID | FM6EPY2G | Identifiant de requête (1 à 64 caractères imprimables) |
| F_SEQUENCE | U2TSJNDK | Numéro de séquence (anti-rejeu applicatif) |
| F_TIMESTAMP | WSIKXH6D | Horodatage Unix en secondes |
| F_PAYLOAD | M8H3WN1A | Charge utile de la requête |
| F_CODE | O61LIB76 | Code de résultat (réponse) |
| F_ERROR | ACK23R9V | Message d'erreur |
| F_DATA | Z9RNKVNI | Données de la réponse |
| F_CPU | NQEUT83C | Charge CPU globale (%) |
| F_MEM_TOTAL | OBPR0MUM | Mémoire totale (octets) |
| F_MEM_USED | HEFAS2ZL | Mémoire utilisée (octets) |
| F_UPTIME | CZCOSK5I | Durée de fonctionnement (secondes) |
| F_PUBKEY | E64HTOE8 | Clé publique X25519 (base64, 32 octets) |
| F_NONCE | OM9I97OI | Nonce de handshake (base64, 32 octets) |
| F_MAC | G6SYCUJY | Empreinte HMAC-SHA256 (base64, 32 octets) |
| F_LIMIT | PB6TPL4T | Nombre maximal d'éléments (1 à 200) |
| F_PROCESSES | FK5ZRCG0 | Liste de processus |
| F_PID | KR412OAW | Identifiant de processus |
| F_NAME | EKKHLZMI | Nom (processus) |
| F_MEMORY | CZPSS52L | Mémoire d'un processus (octets) |
| F_DISKS | D8K6JQPB | Liste de systèmes de fichiers |
| F_MOUNT | FZYIV0DC | Point de montage |
| F_TOTAL | Z1LT6X5E | Capacité totale (octets) |
| F_AVAILABLE | BDE9X3XX | Espace disponible (octets) |
| F_KEYID | YLNF6PHO | Identifiant de la clé PSK utilisée (HELLO) |
| F_GAME_ID | GKG80YIL | Identifiant de jeu (minuscules, chiffres, tirets) |
| F_TITLE | Y1GICSCY | Titre du jeu |
| F_BACKEND | HDOH0FHP | Nom du backend de gestion (native, lutris) |
| F_BACKEND_REF | P5PYXTRS | Référence propre au backend (ex. slug Lutris) |
| F_STATE | SJ2L9VXM | État du jeu (registered, prepared, installed, failed) |
| F_LOCATION | QKMX4VCC | Emplacement de stockage du jeu, si connu |
| F_GAMES | R016N32N | Liste de jeux |
| F_INSTALLED | SY8CDWL9 | Résultat de vérification d'installation (booléen) |
| F_LUTRIS_STATE | SXSUD9QF | État de détection Lutris (NotInstalled, Available, etc.) |
| F_INSTALL_KIND | EDFRR879 | Type d'installation détecté (SystemPackage, Flatpak, Snap, Unowned, etc.) |
| F_DISTRIBUTION | UDNI3YY8 | Distribution détectée (debian, ubuntu, arch, fedora, ou inconnue) |
| F_PACKAGE_MANAGER | K7BQT81C | Gestionnaire de paquets (dpkg, pacman, rpm) |
| F_PACKAGE_NAME | UPMYS0FH | Nom exact du paquet propriétaire de l'exécutable |
| F_PACKAGE_VERSION | EU9AYK68 | Version complète du paquet, révision comprise |
| F_UPSTREAM_VERSION | EQSQGISM | Version amont de l'application, sans révision de paquet |
| F_BINARY_PATH | QOKURWE5 | Chemin réel de l'exécutable |
| F_LUTRIS_ID | JJAKU57J | Identifiant de la ligne games.id de Lutris |
| F_RUNNER | D9GJ8TXN | Runner Lutris du jeu (wine, linux, etc.) |
| F_CONFIG_PATH | TXTD4HTT | Identifiant de configuration Lutris (fichier games/<configpath>.yml) |
| F_RUN_STATE | MBL7W0JQ | État du processus (not_running, running, stopping, exited, failed) |
| F_STARTED_AT | TSST9GVG | Date de lancement du processus (secondes Unix) |
| F_EXIT_CODE | D47ROUWF | Code de sortie du processus |
| F_PLAYTIME_SECS | WRS4EEC3 | Temps de jeu cumulé (secondes) |
| F_SESSIONS | CQL6EGX8 | Nombre de sessions comptabilisées |
| F_LAST_LAUNCH_AT | P7DZ702W | Date du dernier lancement (secondes Unix) |
| F_LAST_END_AT | B0QV07DU | Date de la dernière fin de session (secondes Unix) |
| F_SECTION | EBS8YVLN | Section d'un fichier de jeu Lutris (game, system, runner) |
| F_CONFIG_KEY | GJPGE3U8 | Clé d'une section de fichier de jeu |
| F_CONFIG_VALUE | AXVHAGUW | Valeur scalaire d'une clé de fichier de jeu |
| F_SECTIONS | FDLQ921U | Sections et clés d'un fichier de jeu (objet section → objet clé → valeur) |
| F_SORTNAME | XUZTYPS3 | Nom de tri du jeu Lutris |
| F_INSTALLER_SLUG | NK6ZFOQH | Slug de l installateur Lutris |
| F_PARENT_SLUG | CBK6D9NM | Slug du jeu parent Lutris |
| F_GAME_EXECUTABLE | QB843QCT | Executable configure du jeu (colonne inutilisee ou cle game.exe) |
| F_GAME_UPDATED | SVC3D2CC | Date updated de la ligne games |
| F_LASTPLAYED | AJT2Q80U | Derniere utilisation (secondes Unix) |
| F_INSTALLED_AT | I0P5GMR6 | Date d installation (secondes Unix) |
| F_GAME_YEAR | SDKS0AJC | Annee de sortie du jeu |
| F_PLAYTIME_HOURS | O3H0NGPM | Temps de jeu Lutris en heures |
| F_GAME_SERVICE | WNSP2M6S | Service d origine du jeu |
| F_SERVICE_ID | C53Q6L2H | Identifiant externe du jeu chez le service |
| F_DISCORD_ID | X4Z57HI3 | Identifiant Discord du jeu |
| F_CATEGORIES | B6ID836G | Categories associees au jeu |
| F_IS_HIDDEN | X6DAN64E | Jeu masque via la categorie .hidden |
| F_IS_FAVORITE | JWRCHE2I | Jeu favori via la categorie favorite |
| F_ART_PATH | H0LUNNIQ | Chemin d illustration local resolu |
| F_ART_KIND | S2JZ0UBA | Type d illustration (coverart, banner, icon) |
| F_ART_EXISTS | WA7YUCCQ | Vrai si le fichier d illustration existe reellement |
| F_RUNNERS | EVYA1JK1 | Definitions de runners et etat installe |
| F_RUNTIME_COMPONENTS | PEGMMQ15 | Composants du runtime presents |
| F_DEPENDENCIES | X47ZC9OJ | Outils systeme detectes |
| F_CONFIG_DIR | CMVZJTC3 | Repertoire de configuration Lutris |
| F_DATA_DIR | K53FDRPV | Repertoire de donnees Lutris |
| F_DB_PATH | RM71D4T0 | Chemin de pga.db |
| F_GAMES_DIR | N4C06W3S | Repertoire des fichiers YAML de jeu |
| F_COVERART_DIR | QMOGRLWR | Repertoire des jaquettes |
| F_BANNERS_DIR | DRA94YXG | Repertoire des bannieres |
| F_ICONS_DIR | VG6JADKC | Repertoire des icones |
| F_RUNNER_NAME | C201XCD6 | Nom du runner |
| F_RUNNER_SOURCE | XGVT7BHC | Origine de la definition (python, json) |
| F_RUNNER_INSTALLED | PSI17AH9 | Vrai si l installation du runner est prouvee |
| F_RUNNER_VERSION | VU12P0PX | Version lue sur une commande reelle |
| F_COMPONENT_VERSION | XYIE8BHZ | Version d un composant du runtime |
| F_TOOL_AVAILABLE | GON3MD1G | Vrai si un outil systeme est present |
| F_COMPONENT_NAME | IET0SOMU | Nom du composant runtime |
| F_TOOL_NAME | MR8MK8BW | Nom de l outil systeme |
| F_ART | G6S2KS6D | Illustrations locales resolues d un jeu |

## Codes de réponse

| Nom | Identifiant | Description |
|---|---|---|
| C_OK | NE89Y4F1 | Succès |
| C_BAD_REQUEST | DIQBM6O6 | Requête mal formée, paramètre invalide ou champ inconnu |
| C_UNKNOWN_OP | BCWU35AR | Opération inconnue |
| C_VERSION_UNSUPPORTED | N16NFEOO | Version de protocole non prise en charge |
| C_REPLAY | A9V8KSF4 | Séquence déjà utilisée ou trop ancienne |
| C_UNAUTHORIZED | OEUEB7JU | Niveau d'accès insuffisant |
| C_INTERNAL | UFVOJUJH | Erreur interne |
| C_TIMESTAMP | G0DBBIE1 | Horodatage hors de la fenêtre tolérée (±30 s) |
| C_AUTH_FAILED | FEOYJTS5 | Échec d'authentification du handshake |
| C_BUSY | GSP4F532 | Serveur saturé : nombre maximal de connexions atteint |
| C_NOT_FOUND | UCNRSZJT | Élément introuvable |
| C_CONFLICT | N9539R2D | Élément déjà existant |
| C_INVALID_STATE | Q1HAD2Y3 | Opération impossible dans l'état actuel du jeu |
| C_BACKEND_ERROR | HSWRMK7L | Erreur du backend de gestion (indisponible, non implémenté ou échec) |

Identifiants retirés : aucun à ce jour.
