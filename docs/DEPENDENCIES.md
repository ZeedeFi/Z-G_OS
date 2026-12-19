# Dépendances (v0.4.2)

Versions réellement résolues dans `Cargo.lock` ; licences lues dans les métadonnées des paquets.
Toolchain de référence : rustc/cargo 1.85.1 (conda-forge). rustup est inaccessible depuis l'environnement de développement.
Les versions sont épinglées (`=`) ou plafonnées lorsque les versions récentes exigent un rustc plus récent.

## Dépendances d'exécution

| Nom | Version | Licence | Rôle | Justification | Limites |
|---|---|---|---|---|---|
| serde | 1.0.197 | MIT OR Apache-2.0 | Sérialisation (ACS, bibliothèque de jeux, trousseau) | Standard de fait | Épinglée pour rustc 1.85 |
| serde_json | 1.0.114 | MIT OR Apache-2.0 | Format JSON du protocole et des fichiers | Standard | Idem |
| sysinfo | 0.30.13 | MIT | CPU, mémoire, uptime, processus, disques | Évite de lire /proc à la main | API 0.30 ; mesure CPU sur deux relevés espacés |
| tokio | 1.54.1 | MIT | Runtime asynchrone, socket Unix, délais, sémaphore | Référence de l'écosystème | Fonctionnalités limitées : rt-multi-thread, macros, net, io-util, sync, time |
| tracing | 0.1.44 | MIT | Événements structurés (journal) | Standard de l'écosystème tokio | — |
| tracing-subscriber | 0.3.23 | MIT | Sortie du journal sur stderr | Standard ; features limitées à `fmt` et `ansi` | Pas de filtre par variable d'environnement (feature env-filter non activée) |
| x25519-dalek | 2.0.1 | BSD-3-Clause | Échange de clés X25519 | Implémentation dalek maintenue | Feature `static_secrets` activée |
| curve25519-dalek | 4.1.3 | BSD-3-Clause | Dépendance de x25519-dalek | — | — |
| hkdf | 0.12.4 | MIT OR Apache-2.0 | Dérivation des clés de session (RFC 5869) | Construction standard | — |
| hmac | 0.12.1 | MIT OR Apache-2.0 | Authentification PSK du handshake | Standard ; vérification à temps constant | — |
| sha2 | 0.10.9 | MIT OR Apache-2.0 | SHA-256 (transcription, HKDF, HMAC) | Standard | — |
| chacha20poly1305 | 0.10.1 | Apache-2.0 OR MIT | Chiffrement authentifié des trames | AEAD standard | Pas de rotation de clé de session (une session = une clé) |
| getrandom | 0.2.17 | MIT OR Apache-2.0 | Aléa du système (clés, nonces, identifiants de clé) | Source du noyau | — |
| base64 | 0.22.1 | MIT OR Apache-2.0 | Encodage des champs binaires dans le JSON | Standard | — |
| nix | 0.29.0 | MIT | `getuid` pour contrôler l'appelant | Bindings POSIX sûrs | Feature `user` uniquement |
| rusqlite | 0.32.1 | MIT | Lecture seule de `pga.db` (base de bibliothèque Lutris) | API sûre au-dessus de SQLite | Feature `bundled` : SQLite compilé depuis la source |

## Dépendances de développement (tests uniquement)

| Nom | Version | Licence | Rôle | Limites |
|---|---|---|---|---|
| proptest | 1.5.0 | MIT OR Apache-2.0 | Fuzzing par propriétés (parseur ACS, schémas, framing, trousseau) | Version 1.5.0 : les versions récentes exigent rustc 1.88. Pas de fuzzing guidé par la couverture |

## Dépendances transitives notables

rand_core 0.6.4, rand 0.8.8, regex-syntax 0.8.12, tracing-core 0.1.36 (MIT, MIT OR Apache-2.0).

Les crates `zos-*` sont sous licence `UNLICENSED` (projet interne). La crate `zos-games` ne dépend que de serde et serde_json.

## Ajout de l'étape LutrisDetector

Aucune nouvelle dépendance externe. `zos-lutris` n'utilise que la bibliothèque standard Rust. Les accès système
(PATH, fichiers, commandes) sont isolés derrière des traits, ce qui permet de tester sans Lutris ni paquets réels.

## Ajout de la découverte Lutris (v0.4.2)

`rusqlite` 0.32.1 avec la feature `bundled` lit `pga.db`. SQLite (domaine public) est compilé par `cc` au moment
de la construction : aucune bibliothèque SQLite système n'est requise. Le crate n'est utilisé qu'en mode lecture
seule et n'est pas exposé dans l'API publique du projet. `rusqlite` est aussi une dépendance de développement de
`zos-modules`, pour créer les bases synthétiques des tests.

## Ressources intégrées (zos-ui)

| Nom | Version | Licence | Rôle | Fichiers |
|---|---|---|---|---|
| Source Sans 3 | 3.052R | SIL OFL 1.1 | Typographie de l'interface (Light, Regular, Semibold, Bold) | `crates/zos-ui/assets/fonts/` (texte de licence : `OFL.txt`) |
