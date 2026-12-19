# Assets audio Z-G OS UI

Les FLAC fournis sont conservés comme masters. L'UI intègre et lit les effets WAV PCM s16le
générés sans rééchantillonnage; les SFX sont pré-décodés une seule fois en mémoire. La musique
d'accueil est embarquée en FLAC sans perte (42 Mo au lieu de 111 Mo en WAV, limite GitHub) et
boucle en flux à 65 %. Les effets jouent sur une voix unique à 80 % (son de fête/bienvenue à
60 %) : un nouveau son coupe immédiatement le précédent, comme sur les interfaces PS3/PS4/PS5,
pour éviter l'empilement et les résidus lors d'un défilement rapide.

| Fichier UI | Source | Rôle |
|---|---|---|
| `bgm_home.flac` | master WAV de la musique d'accueil, encodé sans perte | Musique de fond, boucle avec reprise après veille |
| `sfx_welcome.wav` | `bienvenu.flac` | Animation de bienvenue au démarrage, une seule fois |
| `sfx_notification.wav` | `notification system.flac` | Toasts / notifications système |
| `sfx_focus_move.wav` | `mouvement focus.flac` | Déplacement du focus partout dans l'UI |
| `sfx_keyboard_focus.wav` | `16. Focus Move in Keyboard Psfx Focus Move.flac` | Réservé au clavier virtuel |
| `sfx_confirm.wav` | `enter_open_ok.flac` | Confirmations et lancement |
| `sfx_cancel.wav` | `05. Cancel Psfx Cancel.flac` | Retour/annulation, sauf clavier virtuel et fermeture du centre de contrôle |
| `sfx_dialog_popup.wav` | `boiteialogue_popup.flac` | Ouverture de popup et début d'une opération avec chargement |
| `sfx_open_control_center.wav` | `25. Open Control Center Psfx Open Contro.flac` | Ouverture du centre de contrôle |
| `sfx_close_control_center.wav` | `09. Close Control Center Psfx Close Contr.flac` | Fermeture du centre de contrôle |
| `sfx_open_error_dialog.wav` | `27. Open Error Dialog Psfx Open Error.flac` | Ouverture d'un dialogue d'erreur |
| `sfx_error_text_box.wav` | `12. Error in Text Box Psfx Error in Te.flac` | Erreur dans un champ texte |
| `sfx_error.wav` | `13. Error Psfx Error.flac` | Erreur |
| `sfx_error_toast.wav` | `14. Error Toasts Something Is Broken Psfx Error Toast.flac` | Notification d'erreur |
| `sfx_slider.wav` | `34. Slider Level Meter Psfx Slider Leve.flac` | Curseur/niveau |
| `sfx_switch_off.wav` | `35. Switch Off Psfx Switch Off.flac` | Interrupteur désactivé |
| `sfx_switch_on.wav` | `36. Switch on Psfx Switch On.flac` | Interrupteur activé |

## Associations de la console

La transition de démarrage joue `sfx_welcome.wav`; la transition est gardée par l'état `Boot` et
ne peut donc pas rejouer en revenant d'un jeu. Le toast d'arrivée utilise `sfx_notification.wav`.
La fermeture de l'écran de lancement utilise `sfx_cancel.wav`, jamais le son de bienvenue.

| Interaction | Son |
|---|---|
| Parcourir jeux, médias, réglages et contrôles | `sfx_focus_move.wav` |
| Confirmer une option ou lancer un jeu | `sfx_confirm.wav` |
| Retour, annulation et fermeture d'un menu d'options | `sfx_cancel.wav` |
| Ouvrir un menu/pop-up ou commencer une installation/charge | `sfx_dialog_popup.wav` |
| Ouvrir/fermer le centre de contrôle | `sfx_open_control_center.wav` / `sfx_close_control_center.wav` |
| Activer/désactiver une option ou sortir/reprendre de veille | Sons `sfx_switch_on.wav` / `sfx_switch_off.wav` |

Les FLAC de saisie clavier, curseur, code d'accès, capture, assistant et reconnaissance faciale ne
sont pas fournis dans ce dossier. Le son `sfx_keyboard_focus.wav` reste inutilisé tant que le
clavier virtuel n'est pas implémenté.
