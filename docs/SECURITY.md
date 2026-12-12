# Sécurité de Z-OS_API (v0.5.2)

Ce document décrit le modèle de menace, les mécanismes **implémentés et testés**, et les limites connues.
Il n'a pas été audité par un tiers. La construction de handshake et de canal est assemblée à partir de primitives
RustCrypto et x25519-dalek ; elle doit être relue par un expert avant tout usage réel.

## 1. Modèle de menace

- Attaquant local sans le même uid : ne peut pas se connecter au socket (permissions 0600 dans un répertoire 0700),
  ni lire le trousseau (0600), ni modifier les fichiers du serveur.
- Attaquant local avec le même uid : peut lire le trousseau et contrôler le serveur. **Hors modèle.**
- Attaquant qui intercepte ou modifie les trames sur le socket (ex. processus substitué) : sans la clé du trousseau,
  il ne peut ni répondre au handshake, ni forger ni rejouer une trame.
- Attaquant qui rejoue une trame capturée : refusé par le compteur de transport et par le numéro de séquence ACS.
- Client qui envoie des données malformées : rejeté par validation de schéma ; aucune exception de parseur ne
  remonte (couvert par fuzzing par propriétés).

## 2. Contrôle de l'appelant

- `SO_PEERCRED` fournit l'uid de l'appelant. Uid du serveur → niveau `User` ; root → `Privileged` ; autres → refus.
- Le niveau de chaque opération est déclaré dans le registre et vérifié avant la validation des paramètres.

## 3. Trousseau PSK : rotation et révocation (implémenté)

Fichier : `keyring.json` dans le répertoire de configuration, mode 0600, écriture atomique.

| État | Connexions acceptées | Usage |
|---|---|---|
| `active` | oui | clé utilisée par les clients pour se connecter (une seule) |
| `retiring` | oui | ancienne clé pendant une transition de rotation |
| `revoked` | non | refusée immédiatement, irréversible |

- **Rotation** : `zos-api keys rotate` crée une clé active et passe l'ancienne en `retiring`. Les clients qui n'ont
  pas encore été mis à jour restent connectés.
- **Révocation** : `zos-api keys revoke ID` passe la clé en `revoked`. Le serveur relit le trousseau à chaque
  handshake : la révocation prend effet à la connexion suivante, sans redémarrage.
- **Limite** : une session déjà établie avec une clé révoquée reste active jusqu'à `max_session` (par défaut 1 h).
  Il n'existe pas encore de coupure immédiate des sessions en cours.
- **Contrôles** : permissions refusées si lisibles par le groupe ou les autres ; identifiants de clé au format
  8 caractères A-Z0-9 ; refus des identifiants dupliqués et de plus d'une clé active.
- **Tests** : rotation sans coupure, révocation sans redémarrage (test sur socket), refus de fichiers mal formés,
  de permissions larges, de doublons.

## 4. Handshake et canal (protocole v2)

- Identifiant de clé inclus dans la transcription : un serveur ne peut pas substituer une autre clé.
- MAC HMAC-SHA256 des deux côtés sur la transcription : authentification mutuelle par la clé partagée.
- Secrets X25519 de faible ordre refusés (`was_contributory`).
- Clés de session distinctes par sens (HKDF, sel = transcription).
- Trames ChaCha20-Poly1305, AAD fixe, compteur 64 bits strictement croissant par sens.
- Tests : aller-retour, mauvaise clé des deux côtés, identifiant falsifié, transcription modifiée, point de faible ordre,
  altération, rejeu, désordre, trame d'une session précédente.

## 5. Limites de connexion et délais (implémenté)

| Paramètre | Valeur par défaut | Effet |
|---|---|---|
| `max_connections` | 64 | au-delà : réponse `C_BUSY` puis fermeture |
| `handshake_timeout` | 10 s | connexion muette fermée |
| `idle_timeout` | 300 s | session inactive fermée |
| `max_session` | 3600 s | durée maximale d'une session |

Tests sur sockets réels : saturation (slot libéré ensuite), handshake muet, inactivité, durée maximale.

## 6. Anti-rejeu : trois couches

1. Transport : compteur par sens dans le nonce ; un rejeu ou un désordre fait échouer le déchiffrement et ferme la connexion.
2. Applicatif : fenêtre de 64 numéros de séquence ACS par session (`C_REPLAY`).
3. Horodatage : requêtes hors de ±30 s refusées (`C_TIMESTAMP`).

## 7. Journalisation

- `tracing` sur stderr. Aucun secret, aucune clé, aucun contenu de requête n'est journalisé.
- Journalisés : connexions établies (uid, niveau), refus (uid, clé inconnue ou révoquée, MAC invalide), trames rejetées,
  délais, saturation.
- Identifiant de clé journalisé : oui (non secret). Chemins de bibliothèque : non.

## 8. Séparation des privilèges

**Non implémenté.** Le niveau `Privileged` existe dans le modèle mais aucune opération ne l'exige encore.
La conception est décrite dans `docs/PRIVILEGES.md`.

## 9. Tests de robustesse

- Fuzzing par propriétés (proptest, 2000 cas par propriété) : parseur ACS sur chaînes arbitraires et JSON arbitraire,
  mutation d'une requête valide, schémas de handshake, framing, trousseau sur contenu arbitraire.
- **Ce n'est pas un fuzzing guidé par la couverture** : cargo-fuzz exige un toolchain nightly, indisponible ici.

## 10. Lacunes connues

- Pas de rotation automatique ni de révocation qui coupe les sessions en cours.
- La PSK est lisible par tout processus du même uid.
- Pas d'audit externe de la construction cryptographique.
- Pas de limitation de débit par client (seulement le nombre total de connexions).
- Opérations privilégiées absentes : le chemin de privilège n'est pas encore exercé.

## 10bis. Cohérence de la bibliothèque
### Règles de l'étape 2

- Toute opération qui touche aux fichiers persiste son intention (`Preparing` ou `Uninstalling`) avant d'appeler le backend.
  Si cette écriture échoue, le backend n'est pas appelé et aucun fichier n'est touché.
- Un état transitoire rencontré sans réservation (interruption, panique, arrêt) est réconcilié par observation des fichiers :
  contenu absent -> `Registered` ; contenu présent après une désinstallation interrompue -> `Failed` avec le message
  « désinstallation interrompue : fichiers restants conservés ». Le contenu n'est jamais supprimé pour réconcilier.
- Une opération concurrente sur le même jeu reçoit `Busy`. Le marqueur est libéré à la destruction de la réservation.
- Écriture de la bibliothèque : fichier temporaire 0600, synchronisé, renommé, puis répertoire synchronisé.
- Fichier de version inconnue ou corrompu : refus à l'ouverture, sans réécriture.


- Une opération de `GameManager` ne modifie la mémoire qu'après persistance réussie. Un échec d'écriture laisse la
  mémoire identique au dernier état sur disque.
- Les effets de bord des backends (création ou suppression de dossiers) ne sont pas annulés automatiquement : un
  retour arrière pourrait supprimer des fichiers placés par l'utilisateur. Le prochain `verify` resynchronise l'état.

## 11. Détection Lutris (zos-lutris)

- Aucun appel shell. Les commandes sont lancées avec des arguments séparés, sans shell.
- Commandes autorisées : `dpkg -S`, `dpkg-query -W`, `pacman -Qo`, `rpm -qf`. Aucune autre.
- Résolution des programmes dans les seuls répertoires de confiance `/usr/sbin`, `/usr/bin`, `/sbin`, `/bin`.
  Le PATH de l'appelant n'est jamais lu. Un programme absent de ces répertoires est signalé `NotFound`.
- Chaque exécutable résolu doit être un fichier régulier, appartenant à root, non inscriptible par le groupe ni
  par les autres, dont le chemin réel reste dans un répertoire de confiance, lui-même non inscriptible par d'autres.
  Tout écart produit `UntrustedExecutable` et interrompt la résolution au premier candidat, sans chercher ailleurs.
- Environnement de l'enfant : PATH fixé à `/usr/sbin:/usr/bin:/sbin:/bin`, `LC_ALL=C`, `LANG=C`, entrée standard
  fermée, aucune variable héritée.
- Délai de 5 s par requête. Sortie limitée à 64 KiB pour stdout et stderr, chacun séparément ; un dépassement
  sur l'un ou l'autre produit `OutputTooLarge`. La mémoire reste bornée : au plus 64 KiB + 1 octet par flux.
- Aucun privilège élevé, aucune installation de paquet, aucune modification du système.
- Entrées relatives du PATH ignorées (pas d'exécution depuis le répertoire courant).
- Chemins Flatpak et Snap refusés avant toute requête.
- Nom de paquet validé avant toute utilisation : une ligne de diversion dpkg n'est jamais prise pour un paquet.
- Les sorties de commandes ne sont jamais journalisées telles quelles ; seuls les états sont exposés.

## 12. Découverte Lutris : lecture de `pga.db`

- Ouverture avec `SQLITE_OPEN_READ_ONLY` : aucune instruction d'écriture n'est possible, même en cas d'erreur.
  La bibliothèque SQLite est compilée depuis la source (feature `bundled`), sans bibliothèque système.
- Délai d'attente de 1,5 s : une base tenue par Lutris produit `DatabaseLocked`, jamais une attente infinie.
- Le schéma est vérifié avant toute lecture (`PRAGMA table_info`). Une colonne requise absente produit
  `SchemaUnknown` avec la liste ; aucune migration n'est déclenchée.
- Seules les colonnes connues sont lues. Aucun fichier YAML n'est lu, aucune commande lue en base n'est exécutée.
- Lutris n'est jamais lancé par la découverte. Les tests utilisent des bases synthétiques en répertoire temporaire.
- Aucune donnée utilisateur n'est modifiée ; un test vérifie que le fichier de base est identique avant et après lecture.
- Les erreurs SQLite sont transmises par leur code d'état, sans contenu de ligne dans le message.

## 13. Lancement et supervision de processus

- **Forme de commande unique** : `lutris:rungameid/<id>`. La forme par slug est refusée : elle peut afficher une
  boîte de dialogue ou déclencher une installation. Aucun autre argument n'est ajouté.
- **Identifiant** : entier de 1 à 18 chiffres, sans signe, sans zéro initial, sans espace. `0`, `042`, `-1`,
  `42/1`, `../42` et `42;…` sont refusés avant toute construction de commande.
- **Aucun shell** : `std::process::Command` reçoit un programme et des arguments séparés. Rien n'est interprété.
- **Binaire** : chemin absolu, exécutable, identique au chemin validé par la détection. Un lien modifié entre la
  détection et le lancement produit un refus.
- **Environnement** : `env_clear`, PATH fixe `/usr/sbin:/usr/bin:/sbin:/bin`, puis liste blanche de variables
  (`HOME`, `LANG`, `DISPLAY`, `WAYLAND_DISPLAY`, `XAUTHORITY`, `DBUS_SESSION_BUS_ADDRESS`, `XDG_*`).
  `LD_PRELOAD`, `PYTHONPATH` et toute variable non listée ne passent pas. Une valeur vide ou contenant `\0` est ignorée.
- **Flux** : stdin, stdout et stderr sont fermés (`Stdio::null`). Un processus bavard ne bloque pas Z-OS_API et
  aucun contenu de jeu ne remonte dans nos journaux.
- **Groupe de processus** : l'enfant est lancé dans son propre groupe (`process_group(0)`). Les signaux visent ce
  groupe et les seuls processus qui portent l'ancre `LUTRIS_GAME_UUID` de notre lancement, avec le même uid.
  SIGTERM, puis SIGKILL après 5 s. Aucun processus sans cette ancre n'est signalé, aucun processus existant n'est
  adopté.
- **Instance existante** : si un processus du même uid exécute déjà le binaire Lutris validé, le lancement est
  refusé. Sans ce refus, la commande serait transmise à l'instance ouverte et le jeu sortirait de notre supervision.
- **Lecture de `/proc` uniquement** : `status`, `cmdline` et `environ` sont lus pour les processus du même uid. Rien
  n'est écrit. Une ancre absente ou mal formée n'est jamais remplacée par une valeur devinée.
- **Code de retour** : lu dans `<tmpdir>/lutris-<uuid>`, jamais écrit ni supprimé. Une valeur illisible donne un
  code inconnu.
- **Pas d'escalade** : le lancement n'exige pas `Privileged` et ne demande aucun droit supplémentaire.
- **Journal** : PID, état et code de sortie seulement. Jamais la ligne de commande complète du jeu.
- **Limites connues** : l'ancre ne fonctionne que si Lutris tourne sous le même uid ; un jeu lancé hors de Lutris
  reste hors de portée ; un redémarrage de Z-OS_API perd l'ancre ; le comportement sur une installation Lutris réelle
  n'a pas été vérifié. Voir `docs/LUTRIS_SUPERVISION.md`.

## Registre JSON des jeux (v0.5.1)

- **Propriété** : le fichier de bibliothèque appartient à l'utilisateur et n'est lisible que par lui (0600, répertoire
  0700). Aucun privilège élevé n'est demandé pour le lire ou l'écrire.
- **Écriture atomique** : fichier temporaire 0600, `fsync`, renommage, `fsync` du répertoire. Un arrêt brutal ne
  laisse jamais un fichier partiel. Aucune donnée n'est supprimée pour « réparer » un état incertain.
- **Validation stricte** : identifiant, titre, backend, référence et statistiques sont contrôlés à la lecture et à
  l'écriture. Un fichier corrompu, d'une version inconnue ou d'un autre type (marqueur `kind` différent) est refusé
  et laissé intact : il n'est jamais réécrit pour masquer l'erreur.
- **Pas d'identité ambiguë** : le marqueur `"kind": "z-games-library"` distingue ce fichier du registre des
  opérations ACS. Un fichier d'un autre type ne peut pas être pris pour une bibliothèque.
- **Pas d'évasion de chemin** : un identifiant de jeu ne peut contenir ni séparateur, ni `..`; il est validé avant
  tout usage par un backend.
- **Limites** : un fichier modifié par un autre programme avec des valeurs cohérentes n'est pas détecté (aucune
  signature) ; le temps de jeu n'est qu'une mesure de Z-OS_API, pas une preuve.
