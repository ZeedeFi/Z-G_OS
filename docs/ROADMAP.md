# Feuille de route technique (v0.5.2)

Ce document remplace les discussions de priorité : il donne l'état constaté du code, les manques réels, et l'ordre
de développement retenu avec ses dépendances.

## 1. Ce qui existe et fonctionne (testé)

| Domaine | État |
|---|---|
| Transport Unix, handshake PSK, canal chiffré, anti-rejeu, limites | Complet et testé sur sockets réels |
| Dispatcher ACS, schémas stricts, registre généré (v9, 85 identifiants) | Complet |
| SystemMonitor, ProcessList, StorageList | Lecture seule, cache borné |
| GameManager : états, persistance atomique, opérations concurrentes, reprise après panne | Complet pour le backend natif |
| Registre JSON des jeux (format v3) : marqueur de fichier, migration v1/v2 -> v3, validation stricte, écriture atomique | v0.5.1, testé sur fichiers synthétiques |
| Métadonnées durables par jeu : temps de jeu, sessions, dernière session, code de sortie | v0.5.1, comptage testé au lancement, à l'état et à l'arrêt |
| Exposition par ACS des statistiques : `GAME_STATS`, et mêmes champs dans `GAME_GET` / `GAME_LIST` | v0.5.2, testé sur socket réel |
| Détection Lutris (paquet officiel, version validée) | Testée avec doublures ; installation réelle non vérifiée |
| Découverte des jeux Lutris (`pga.db`, lecture seule) | Complet |
| Lancement `lutris:rungameid/<id>` sans shell, environnement limité | Complet |
| Supervision : lancement, état, arrêt (SIGTERM/SIGKILL) | Complet pour un jeu lancé par nous |
| Suivi du vrai jeu Lutris (groupe, refus d'instance, ancre `LUTRIS_GAME_UUID`, code de retour) | v0.5.0, testé avec scripts factices et `/proc` réel |

## 2. Manques constatés, par ordre de dépendance

| # | Manque | Dépend de | Bloquant pour |
|---|---|---|---|
| 1 | Création et modification de la configuration de jeu Lutris (YAML de `configpath`) | découverte, schéma validé sur machine réelle | préparation locale, profils, manettes |
| 2 | Préparation et désinstallation via Lutris (aujourd'hui `NotImplemented`) | 1 | cycle complet sans Lutris ouvert |
| 3 | Adoption d'un jeu lancé avant un redémarrage | 1, registre v3 | continuité après redémarrage du serveur |
| 4 | Métadonnées et vignettes (`GameMetadata`) | statistiques exposées (fait) | interface, catalogue |
| 5 | Manettes (`ControllerManager`) | statistiques exposées (fait) | jouer sans clavier |
| 6 | Comptes, mises à jour, réseau, audio, Bluetooth | rien de structurant | OS complet |
| 7 | Séparation des privilèges (`zos-priv`, polkit) | tout ce qui écrit hors du dossier utilisateur | installation système |
| 8 | Interface graphique (`Z-UI_*`) | 4, 5 | usage quotidien |

## 3. Ordre retenu

1. **Configuration Lutris (manque 1)** — lecture du YAML de `configpath`, validation stricte, écriture atomique.
   À traiter seulement quand le schéma YAML aura été relevé sur une vraie installation (le format n'est pas
   documenté). Tant que ce relevé n'existe pas, l'étape reste bloquée : ne pas inventer de format.
2. **Préparation et désinstallation (manque 2)** — après 1.
3. **Métadonnées et manettes (manques 4, 5)** — l'exposition ACS des statistiques est faite (étape 6, v0.5.2).
4. **Interface (manque 8)** — après 4 et 5.

## 4. Règles de travail

- Une fonctionnalité à la fois, testée, documentée, avec une archive vérifiée.
- Aucun test sur une installation Lutris réelle avant la machine de l'utilisateur.
- Aucune donnée utilisateur modifiée : les tests utilisent des répertoires temporaires et des bases synthétiques.
- Une fonctionnalité non vérifiée est annoncée comme telle.
- Le registre JSON des jeux et le registre des opérations ACS restent deux fichiers distincts ; le marqueur
  `kind` empêche de les confondre.
