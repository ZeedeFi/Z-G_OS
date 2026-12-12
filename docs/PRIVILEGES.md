# Séparation des privilèges : conception

**Statut : conception uniquement. Aucune ligne de ce document n'est implémentée à ce jour.**

## 1. Problème

Certaines opérations futures devront agir au-delà de l'utilisateur : montage de disques, mises à jour système,
gestion de comptes, services réseau. Le processus principal de Z-OS_API tourne sous l'uid de l'utilisateur. Lui donner
des droits élevés élargirait la surface d'attaque de tout le serveur.

## 2. Principe proposé

Un processus d'aide minimal, `zos-priv`, exécute uniquement une liste fermée d'actions, chacune correspondant à un
identifiant ACS. Le processus principal lui transmet la demande ; il ne lui transmet jamais une commande shell.

- Le processus principal n'a aucun privilège supplémentaire.
- `zos-priv` n'accepte que des requêtes ACS validées par schéma, sur un socket dédié.
- Chaque action de `zos-priv` est une fonction Rust fixe ; aucune exécution de commande arbitraire.

## 3. Autorisation

Deux barrières successives :

1. Niveau de l'opération (`Privileged`) vérifié par le dispatcher, comme aujourd'hui.
2. Autorisation système par **polkit** pour l'action demandée (identifiant d'action dédié par opération).
   polkit est une API Linux existante : on ne réimplémente pas de contrôle d'accès maison.

## 4. Communication

- Socket Unix dédié, appartenant à `root`, accessible au seul groupe ou à l'uid autorisé.
- Même format ACS que le transport principal ; authentification par SO_PEERCRED et polkit, pas de PSK partagée.
- Délais et limites de connexions identiques au transport principal.

## 5. Opérations candidates (non décidées)

| Opération | Justification | Risque principal |
|---|---|---|
| Montage/démontage de volumes | Gestion du stockage | Accès à des données d'autres utilisateurs |
| Application de mises à jour | UpdateManager | Exécution de code arbitraire si mal validée |
| Gestion de comptes | AccountManager | Élévation de privilèges |

Chaque opération doit faire l'objet d'une fiche avant implémentation : entrées, effets, vérifications, tests.

## 6. Critères de sortie de la phase de conception

- Liste fermée d'actions validée.
- Identifiants d'action polkit définis.
- Test de la frontière : une requête forgée depuis un uid non autorisé est refusée.
- Aucune opération destructive dans les tests (répertoires temporaires uniquement).
