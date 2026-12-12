# Z-OS_API

API système de Z-G OS, écrite en Rust. Version 0.5.2.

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
