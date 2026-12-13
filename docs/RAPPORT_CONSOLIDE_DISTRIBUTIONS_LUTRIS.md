# Rapport consolidé : Lutris sur Debian/Ubuntu, Arch Linux et Fedora

**Statut : étude uniquement.** Aucun code d'intégration n'a été écrit. Aucun paquet n'a été installé. Aucun fichier système
n'a été modifié. Ce rapport complète `RAPPORT_INDEXEUR_LUTRIS.md` (Debian/Ubuntu 0.5.14).

## 0. Méthode, sources et limites

| Distribution | Ce qui a été lu | Ce qui n'a PAS pu être lu |
|---|---|---|
| Debian/Ubuntu | **Code source** du paquet `lutris` 0.5.14-2 (téléchargé et extrait, lecture seule) | Rien d'essentiel |
| Arch Linux | Fiche officielle (0.5.23-2, dépôt `extra`), **liste des fichiers**, dépendances, licence | **Code source** : le paquet `.pkg.tar.zst` est inaccessible (aucun miroir résolu depuis cet environnement) |
| Fedora | Fiche officielle Rawhide (0.5.23-2.fc46), **liste des fichiers**, dépendances, changelog | **Code source** : le SRPM et le spec courant ne sont pas accessibles |

Sources consultées :
- Arch : `https://archlinux.org/packages/extra/any/lutris/` et `.../files/` ; dépôts `extra-testing` (0.5.23-1) et `extra-staging` (0.5.19-7) vus dans les résultats de recherche.
- Fedora : `https://packages.fedoraproject.org/pkgs/lutris/lutris/fedora-rawhide.html`.
- Non retenus comme sources de comportement : un spec openSUSE (`build.opensuse.org`, 0.5.20, non officiel Fedora), les AUR `lutris-git` (paquet communautaire, non officiel).

**Conséquence importante** : pour Arch et Fedora, nous ne connaissons que **les chemins, les noms de fichiers et les
dépendances**. Le schéma de `pga.db`, les formes de lancement et les options de ligne de commande **ne sont pas
vérifiés** pour ces versions. Toute affirmation de comportement ci-dessous est marquée en conséquence.

## 1. Versions et chemins par distribution

| Élément | Debian/Ubuntu (apt) | Arch Linux (pacman) | Fedora (rpm/dnf) |
|---|---|---|---|
| Version étudiée | 0.5.14-2 (code lu) | 0.5.23-2 (liste de fichiers) | 0.5.23-2.fc46 (liste de fichiers) |
| Dépôt | Ubuntu `universe` / Debian `contrib` | `extra` (0.5.23-2) ; `extra-testing` (0.5.23-1) ; `extra-staging` (0.5.19-7) | Rawhide |
| Licence | GPL-3.0-or-later (`usr/share/doc/lutris/copyright`) | GPL-3.0-only (fiche officielle) | non lue (champ `License` du spec courant non accessible) |
| Exécutable | `/usr/games/lutris` (dans le paquet) | `/usr/bin/lutris` | `/usr/bin/lutris` |
| Code Python | `/usr/lib/python3/dist-packages/lutris/` | `/usr/lib/python3.14/site-packages/lutris/` | `/usr/lib/python3.15/site-packages/lutris/` |
| Données partagées | `/usr/share/lutris/` | `/usr/share/lutris/` | `/usr/share/lutris/` |
| Métadonnées du paquet | `dist-info` absent | `lutris-0.5.23.dist-info/` | `lutris-0.5.23.dist-info/` |
| Commande de requête | `dpkg-query -W -f='${Status} ${Version}' lutris` | `pacman -Q lutris` | `rpm -q lutris` |
| Propriétaire d'un fichier | `dpkg -S <chemin>` | `pacman -Qo <chemin>` | `rpm -qf <chemin>` |

**Points vérifiés dans cet environnement** : `dpkg-query` renvoie le code **1** et le message
`no packages found matching lutris` pour un paquet absent. `pacman` et `rpm` sont absents ici : leur comportement est
**non testé**.

**Observation sur les chemins Python** : le chemin dépend de la version de Python de la distribution (3.14 pour Arch,
3.15 pour Fedora Rawhide). Z-OS_API ne doit donc **jamais** dépendre de ce chemin.

## 2. Dépendances principales

| Fonction | Debian 0.5.14 (lu) | Arch 0.5.23-2 | Fedora 0.5.23-2.fc46 |
|---|---|---|---|
| Interface | `gir1.2-gtk-3.0`, `gir1.2-webkit2-4.1`, `python3-gi` | `gtk3`, `webkit2gtk-4.1`, `python-gobject` | `gtk3`, `webkit2gtk4.1`, `python3-gobject-base` |
| YAML | `python3-yaml` | `python-yaml` | `python3-pyyaml` |
| HTTP | `python3-requests` | `python-requests`, `python-urllib3` | `python3-requests` |
| Images | `python3-pil` | `python-pillow` | `python3-pillow` |
| Recherche de fichiers | `python3-magic` | absent de la liste | « Remove python-magic requirement » (changelog 0.5.23-2) |
| Autres | `python3-lxml`, `python3-distro`, `python3-dbus`, `python3-evdev`, `python3-setproctitle` | idem + `python-moddb`, `python-certifi` | idem + `python3-moddb`, `python3-protobuf`, `python3-pypresence`, `python3-cairo` |
| Outils | `cabextract`, `p7zip`, `unzip`, `curl`, `psmisc`, `x11-xserver-utils`, `mesa-utils`, `vulkan-tools` | `cabextract`, `7zip`, `unzip`, `curl`, `psmisc`, `xorg-xrandr`, `mesa-utils` | `cabextract`, `glx-utils`, `gvfs`, `psmisc`, `libXScrnSaver` |

**Lecture** : les dépendances ne suffisent pas à juger du comportement. Elles indiquent seulement que Lutris 0.5.23
dépend d'un nouvel ensemble de modules Python (protobuf, pypresence, moddb). Elles ne nous concernent pas directement,
puisque Z-OS_API ne doit jamais importer le code Python de Lutris.

## 3. Structure du code : ce qui change entre 0.5.14 et 0.5.23

Comparaison par **noms de fichiers** (listes Arch et Fedora contre le code Debian 0.5.14 lu) :

| Élément | 0.5.14 (Debian) | 0.5.23 (Arch et Fedora) |
|---|---|---|
| `database/saved_searches.py` | absent | **présent** |
| `database/services.py`, `database/sources.py` | présents | présents |
| `util/library_sync.py` | absent | **présent** |
| `search.py`, `search_predicate.py` | absents | **présents** |
| `game_actions.py` | présent | présent |
| `exception_backstops.py` | absent | **présent** |
| `util/sniper.py`, `util/tokenization.py` | absents | **présents** |
| `runners/flatpak.py` | présent | présent |
| `migrations/` | 6 migrations | **10 migrations** (ajoute notamment `migrate_proton_to_wine_dir`, `migrate_ge_proton`, `migrate_multi_system_runners_to_use_platform_dict`, `migrate_hidden_category`) |

**Conclusion** : le schéma SQLite de 0.5.23 a **probablement changé**. La présence de `saved_searches.py` suggère une
nouvelle table. Nous ne pouvons pas le confirmer : le contenu de `database/schema.py` n'est pas accessible pour cette
version. Les noms de migrations suggèrent par ailleurs des changements de données (`platform`, runners, Proton).

## 4. Comportements : ce qui est vérifié et ce qui ne l'est pas

| Point | Debian 0.5.14 | Arch 0.5.23 | Fedora 0.5.23 |
|---|---|---|---|
| Chemin de `pga.db` | `$XDG_DATA_HOME/lutris/pga.db` (`settings.py` L36-38) | non lu (même convention XDG présumée) | non lu |
| Surcharge par `lutris.conf` (`pga_path`) | **vérifié** (`settings.py` L36-38 ; `util/settings.py` L22-33) | non vérifié | non vérifié |
| Schéma de `games` | **vérifié** (`database/schema.py` L5-104) | **non vérifié** | **non vérifié** |
| Migration au démarrage (`syncdb`) | **vérifié** (`startup.py`, `init_lutris`) | non vérifié | non vérifié |
| Lancement `lutris:rungameid/<id>` | **vérifié** dans le code (`gui/application.py` L605-608, L676-689) | **non vérifié** | **non vérifié** |
| Option `-j` (liste JSON) | **vérifié** (`gui/application.py` L456-466, L848-875) | non vérifié | non vérifié |
| Identifiant de configuration (`configpath`) | **vérifié** (`config.py` L14-16) | non vérifié | non vérifié |

**Règle de conception** : tant qu'une ligne n'est pas « vérifiée » pour une version donnée, Z-OS_API doit la traiter
comme **inconnue**, et ne doit pas l'utiliser pour lancer ni pour lire un jeu.

## 5. Détection du type d'installation

Décision validée : **paquets système uniquement**, Flatpak et Snap exclus.

### 5.1 Algorithme proposé (aucune commande n'est exécutée au-delà de la requête de paquet)

1. Résoudre l'exécutable `lutris` dans le `PATH` (sans shell) puis `realpath`.
2. **Rejeter** si le chemin réel est sous `/var/lib/flatpak`, `/snap`, `~/.local/share/flatpak`, ou un wrapper Flatpak
   (ex. `/usr/bin/flatpak` utilisé comme exécutable).
3. Interroger le gestionnaire de paquets selon la famille de la distribution (`/etc/os-release`, champs `ID` et
   `ID_LIKE`). Un identifiant exact passe en premier ; une distribution dérivée n'est acceptée que si `ID_LIKE`
   contient `debian` ou `ubuntu` (implémenté en 0.5.4 : voir `distro_from_family`) :
   - `debian`/`ubuntu` : `dpkg-query` ; état attendu `install ok installed`.
   - `arch` : `pacman -Qo <chemin>` puis `pacman -Q <nom>` ; **nom du paquet attendu : `lutris`** (le nom `lutris-git`
     est un paquet communautaire, non supporté).
   - `fedora`/`rhel` : `rpm -qf <chemin>`.
4. Accepter seulement si le fichier est **attribué à un paquet système** ; un exécutable trouvé dans le `PATH` mais sans
   propriétaire est **non compatible**.
5. Enregistrer `{distribution, gestionnaire, nom du paquet, version, chemin réel}`.

Toutes les commandes sont appelées avec des arguments séparés, sans shell, avec un délai maximal, et sans
privilège élevé. Elles ne modifient rien.

### 5.2 États de détection à produire (explicites, jamais de réparation)

| État | Déclencheur |
|---|---|
| `NotInstalled` | aucun exécutable `lutris` |
| `UnsupportedInstallType` | Flatpak, Snap, ou exécutable sans paquet système |
| `UnsupportedPackage` | paquet système autre que `lutris` (ex. `lutris-git`) |
| `UnvalidatedVersion` | version absente de la liste des versions validées |
| `DatabaseMissing` | `pga.db` introuvable |
| `DatabaseLocked` | `SQLITE_BUSY` pendant la lecture |
| `SchemaUnknown` | colonnes requises absentes ou inattendues |
| `Available` | tous les contrôles passés |

## 6. Différences de comportement entre distributions

Les différences connues sont **des différences de version**, pas des différences de distribution : la même version de
Lutris doit se comporter de la même façon partout, à l'exception des chemins (§1) et des dépendances (§2).

Trois différences sont à traiter dans la conception :

1. **Versions très différentes** : Debian 0.5.14 (verrouillé dans Ubuntu noble) contre Arch et Fedora 0.5.23. Il faut
   donc une liste de versions validées, et non une « version Lutris » unique.
2. **Chemins Python** : aucun effet pour Z-OS_API (nous ne chargeons pas le code Python).
3. **Paquet communautaire** : `lutris-git` sur l'AUR. Il fournit le même exécutable et doit être rejeté par le nom du
   paquet.

## 7. Impact sur l'architecture (consolidation)

Exigences validées précédemment, reprises ici :

- **Lutris reste un backend facultatif** : son absence ou son état ne doit jamais bloquer `GameManager`.
- **La bibliothèque Z-G OS conserve ses données** : même si Lutris est désinstallé ou si une ligne disparaît de
  `pga.db`, l'entrée Z-G OS reste, avec son état `LutrisUnavailable` ou `LutrisRecordMissing`.
- **Identifiant interne Z-G OS** : clé primaire. `lutris_id` (`games.id`), `lutris_slug`, `service`, `service_id`
  sont des références externes. Un doublon de slug devient deux entrées distinctes.
- **Erreurs explicites** : SQLite, verrouillage, migration et schéma inconnu produisent un état explicite. Aucune
  réparation automatique, aucune écriture dans `pga.db`.
- **GameSetupManager** (configuration des jeux Windows indépendamment de Lutris) : conception à définir, non abordée
  dans cette étude.

Composants proposés (conception, rien d'implémenté) :

| Composant | Responsabilité | Dépendances |
|---|---|---|
| `LutrisDetector` | États de §5.2, sans lecture de jeux | commandes de requête de paquets |
| `LutrisSchemaProfile` | ensemble de colonnes attendues, par version validée | aucune |
| `LutrisDiscovery` | lecture en lecture seule de `pga.db` | `rusqlite` (version à épingler) |
| `LutrisLauncher` | lancement `lutris:rungameid/<id>` uniquement | `tokio::process` |

## 8. Ce qu'il faut pour valider Arch et Fedora avant toute intégration

Sans code ni base réels, nous ne pouvons pas comparer les schémas. Trois options, à choisir :

1. **Vous fournissez les paquets** (`lutris-0.5.23-2-any.pkg.tar.zst` pour Arch, `lutris-0.5.23-2.fc46.noarch.rpm`
   pour Fedora) : je les extrais en lecture seule dans `/tmp`, et je lis `database/schema.py`. Il faut vérifier que
   `zstd` et `rpm2cpio` (ou équivalent) sont disponibles ici.
2. **Vous fournissez des bases `pga.db` anonymisées** et la sortie de `lutris -l -j` issues d'installations réelles
   Arch et Fedora (un jeu installé, un jeu non installé, deux installations du même jeu).
3. **Une machine de test** (VM ou conteneur, hors environnement de développement) où Lutris serait installé pour
   relever le schéma et les formes de lancement.

Recommandation : option 1, complétée par l'option 2 pour les fixtures de test. Elle ne modifie rien sur le système.

## 9. Risques et limites

- Schéma de 0.5.23 non connu : une lecture risque de produire des données fausses si le schéma diffère sans erreur
  visible. Il faut donc une vérification des colonnes requises avant toute lecture (§5.2, `SchemaUnknown`).
- Formes de lancement non vérifiées pour 0.5.23 : `lutris:rungameid/<id>` ne doit être utilisé que sur une version validée.
- Licences : Lutris est sous GPL. Aucun code ne doit être copié. Seuls les faits (noms de tables, chemins, formes de
  commande) peuvent être réutilisés, et doivent être réécrits.
- Version de Debian figée à 0.5.14 dans Ubuntu noble : une installation Ubuntu sera probablement plus ancienne que les
  autres distributions.

## 10. Décisions demandées

1. Quelles versions de Lutris doivent être **validées** ? Proposition : 0.5.14 (Debian, code lu) et, après fourniture des
   paquets ou fixtures, 0.5.23 (Arch et Fedora).
2. Quelle option pour valider Arch et Fedora (§8) ?
3. Confirmez-vous le rejet de `lutris-git` (AUR) et des paquets Flatpak et Snap ?
4. Lorsqu'une version n'est pas validée (`UnvalidatedVersion`) : refus de lecture (recommandé) ou lecture avec avertissement ?

Aucune étape de développement ne sera commencée sans votre validation.
