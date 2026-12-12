# Registre JSON des jeux de Z-G OS (format v3)

Ce document décrit le fichier de bibliothèque de Z-G OS. Il ne décrit pas le protocole réseau : le
**registre des opérations ACS** (`acs/registry.tsv`, `acs/REGISTRY.md`) est un autre fichier, avec un autre rôle.
Les deux ne doivent jamais être confondus, ni lus l'un pour l'autre.

## 1. Emplacement et propriétés

- Un seul fichier, nommé `library.json` par défaut (`--library` du serveur, voir `README.md`).
- Permissions `0600`, répertoire `0700`.
- Écriture atomique et durable : fichier temporaire `.<nom>.tmp` en `0600`, `fsync`, renommage, puis `fsync` du
  répertoire. Un arrêt brutal laisse soit l'ancien fichier, soit le nouveau, jamais un mélange.
- Un fichier absent est une bibliothèque vide. Le fichier n'est jamais créé sans écriture réelle.

## 2. Structure

```json
{
  "kind": "z-games-library",
  "version": 3,
  "games": [
    {
      "id": "celeste",
      "title": "Celeste",
      "backend": "lutris",
      "backend_ref": "celeste-lutris",
      "state": "installed",
      "last_error": null,
      "revision": 4,
      "stats": {
        "playtime_secs": 5400,
        "sessions": 3,
        "last_launch_at": 1765000000,
        "last_end_at": 1765001800,
        "last_exit_code": 0
      }
    }
  ]
}
```

### Champs

| Champ | Type | Rôle |
|---|---|---|
| `kind` | chaîne | Marqueur de fichier, `z-games-library`. Absent en v1/v2, contrôlé s'il est présent. |
| `version` | entier | Version du format (1, 2 ou 3 lisible ; 3 écrite). |
| `games` | tableau | Jeux triés par identifiant. |
| `id` | chaîne | Identifiant Z-G OS. Clé primaire, jamais modifiée par une migration. |
| `title` | chaîne | Nom affiché. |
| `backend` | chaîne | Gestionnaire : `native`, `lutris`. |
| `backend_ref` | chaîne ou null | Référence du backend (par exemple le slug Lutris). Conservée telle quelle. |
| `state` | chaîne | `registered`, `preparing`, `prepared`, `uninstalling`, `installed`, `failed`. |
| `last_error` | chaîne ou null | Dernier message d'échec, effacé par une opération réussie. |
| `revision` | entier | Compteur de modifications persistées (0 si absent du fichier). |
| `stats.playtime_secs` | entier | Temps de jeu cumulé, sessions terminées seulement, en secondes. |
| `stats.sessions` | entier | Nombre de lancements comptabilisés. |
| `stats.last_launch_at` | entier ou absent | Date Unix du dernier lancement. |
| `stats.last_end_at` | entier ou absent | Date Unix de la dernière fin de session. |
| `stats.last_exit_code` | entier ou absent | Code de sortie de la dernière session ; absent si le jeu a été arrêté par un signal. |

## 3. Versions et migration

| Version | Apport |
|---|---|
| 1 | Champs de base |
| 2 | `revision` |
| 3 | `stats`, marqueur `kind` |

La lecture applique une migration en mémoire : les champs absents prennent la valeur par défaut déclarée par le
type. Aucun identifiant, aucune référence de backend et aucun état ne sont modifiés.

À l'ouverture, si le fichier d'origine est plus ancien que la version courante, il est réécrit au format courant
(écriture atomique). Si cette écriture échoue (disque en lecture seule, quota), la mémoire reste migrée, le fichier
reste dans son ancien format et la prochaine écriture réussie le met à jour. Aucune donnée n'est perdue.

## 4. Validation stricte

Les règles sont appliquées **à la lecture et à l'écriture**. Une règle violée produit une erreur ; le fichier n'est
jamais réécrit ni corrigé automatiquement.

- `id` : 1 à 64 caractères, minuscules ASCII, chiffres et tirets, sans tiret initial.
- `title` : 1 à 128 caractères, sans caractère de contrôle.
- `backend` : 1 à 16 caractères, minuscules ASCII, chiffres et tirets.
- `backend_ref` : 1 à 128 caractères, sans caractère de contrôle.
- `last_error` : non vide, 1 024 caractères au plus, sans caractère de contrôle.
- Deux jeux ne peuvent pas porter le même `id`.
- `playtime_secs` : 100 ans au plus.
- Une session sans date de lancement, un temps de jeu sans session ou une fin antérieure au lancement sont refusés.
- Version inconnue, JSON invalide, marqueur étranger : refus. Le fichier est laissé tel quel, pour un examen manuel.

## 5. Exposition par ACS (v0.5.2)

Les champs `stats` sont lus par trois opérations, sans recalcul :

| Opération ACS | Identifiant | Retour |
|---|---|---|
| `OP_GAME_STATS` | `FR9RHYL6` | Les cinq champs de statistiques seuls |
| `OP_GAME_GET` | `QPWXHIUL` | Informations du jeu, emplacement et les mêmes champs |
| `OP_GAME_LIST` | `XVBD81FZ` | Liste des jeux, chacun avec les mêmes champs |

Correspondance : `playtime_secs` -> `F_PLAYTIME_SECS`, `sessions` -> `F_SESSIONS`, `last_launch_at` ->
`F_LAST_LAUNCH_AT`, `last_end_at` -> `F_LAST_END_AT`, `last_exit_code` -> `F_EXIT_CODE`. Une valeur `None` du
fichier est absente de la réponse : le client distingue « jamais mesuré » de « mesuré à zéro ».

## 6. Limites connues

- Une session terminée n'est comptée que si Z-OS_API observe sa fin (`run_status` ou `stop`). Un jeu qui se termine
  pendant que le serveur est arrêté n'ajoute pas de temps de jeu.
- Après un redémarrage du serveur, la session en cours n'est pas comptée : sa durée réelle est inconnue.
- Les métadonnées sont exposées en lecture par ACS depuis la v0.5.2 (`OP_GAME_STATS`, `GAME_GET`, `GAME_LIST`).
  Aucune opération ACS ne les modifie : la comptabilisation se fait au lancement, à l'état et à l'arrêt.
- Aucun test n'a été fait sur une installation Lutris réelle.
