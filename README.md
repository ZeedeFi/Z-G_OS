# Z-OS_API

API système de Z-G OS, écrite en Rust. Version 0.5.4.

## Ubuntu

Installation du Lutris officiel (dépôt `universe`) :

```
sudo add-apt-repository universe     # si universe n'est pas activé
sudo apt update
sudo apt install lutris
```

Ubuntu 24.04 fournit `lutris 0.5.14-2`, version validée. Ubuntu 26.04 fournit `0.5.22-1` :
la détection répond `UnvalidatedVersion` tant que le code de cette version n'a pas été relu.
Le paquet place l'exécutable dans `/usr/games/lutris` ; la détection cherche le binaire dans le
PATH, puis dans `/usr/local/bin`, `/usr/bin`, `/usr/games` et `/snap/bin`. Une installation
Flatpak, Snap ou un binaire non possédé par un paquet est refusée explicitement.

Les distributions dérivées d'Ubuntu et de Debian sont acceptées quand `/etc/os-release` déclare
`ID_LIKE=ubuntu` ou `ID_LIKE=debian` (Linux Mint, Pop!_OS, Kali, etc.). Elles utilisent `dpkg` et
le paquet officiel `lutris`. Un dérivé d'Arch ou de Fedora reste refusé (`UnknownDistribution`) :
son paquet officiel n'a pas été vérifié.

Outils de compilation (aucune bibliothèque SQLite système n'est requise, SQLite est compilé
depuis la source) :

```
sudo apt install build-essential curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # rustc 1.85.1
```

Le lancement d'un jeu transmet `DISPLAY`, `WAYLAND_DISPLAY`, `XAUTHORITY` et
`DBUS_SESSION_BUS_ADDRESS` : démarrez `zos-api serve` dans la session de bureau de l'utilisateur
qui lance les jeux, avec `XDG_RUNTIME_DIR` défini.

## Compiler et tester

```
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

Toolchain de référence : rustc 1.85.1. Les versions de dépendances sont épinglées pour cette toolchain.

## Utilisation

```
zos-api serve                              # démarre le serveur sur $XDG_RUNTIME_DIR/zos-api/api.sock
zos-api request H996SCUJ                   # ping
zos-api request G53MGCU2 '{"GKG80YIL":"celeste","Y1GICSCY":"Celeste","HDOH0FHP":"native"}'
zos-api request CBOPEEZ8                 # jeux Lutris lus dans pga.db (lecture seule)
zos-api request FR9RHYL6 '{"GKG80YIL":"celeste"}'   # statistiques durables d'un jeu
zos-api request ZOEUDAAD '{"GKG80YIL":"<id>"}'   # lancer un jeu installé et le superviser
zos-api request ODOERVGX '{"GKG80YIL":"<id>"}'   # état du processus du jeu
zos-api request Y5QNKXC2 '{"GKG80YIL":"<id>"}'   # arrêt propre (SIGTERM, puis SIGKILL)
zos-api keys list | rotate | revoke ID     # gestion du trousseau PSK
```

Les identifiants ACS (`H996SCUJ`, etc.) sont dans `acs/REGISTRY.md`.

## Documentation

- `docs/STATUS.md` : état d'avancement, ce qui est testé et ce qui ne l'est pas.
- `docs/ARCHITECTURE.md` : architecture.
- `docs/SECURITY.md` : modèle de menace, trousseau, handshake, limites.
- `docs/PRIVILEGES.md` : séparation des privilèges (conception).
- `docs/DEPENDENCIES.md` : dépendances, versions et licences.
- `docs/LUTRIS_SUPERVISION.md` : processus de jeu Lutris, ancre `LUTRIS_GAME_UUID` et instance unique.
- `docs/ROADMAP.md` : analyse des manques, ordre de développement et priorités.
- `docs/REGISTRE_JSON.md` : format du registre de jeux de Z-G OS (fichier JSON), versions et migration.
- `docs/CHANGELOG.md` : modifications entre versions.
