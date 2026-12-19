# Assets audio Z-G OS UI

La musique d'accueil est embarquée en FLAC sans perte (`bgm_home.flac`, 42 Mo au lieu de
111 Mo en WAV, limite GitHub) et boucle en flux à **65 %**. Les effets fournis sont des WAV
PCM s16le stéréo (44,1 ou 48 kHz) : ils sont pré-décodés une seule fois, ramenés en mono
48 kHz pour la voix unique (`SfxVoice`) et normalisés. Ils jouent à **80 %**, sauf le son de
fête/bienvenue à **60 %**. Un nouveau son coupe immédiatement le précédent, comme sur les
interfaces PS3/PS4/PS5, pour éviter l'empilement lors d'un défilement rapide.

| Fichier fourni | Variante `Sfx` | Rôle dans l'interface |
|---|---|---|
| `bgm_home.flac` | `BgmHome` | Musique de fond en boucle, reprise après veille |
| `bienvenu.wav` | `Welcome` | Animation de bienvenue au démarrage, une seule fois (60 %) |
| `deck_ui_navigation.wav` | `FocusMove` | Déplacement du focus : carrousel, grille, listes, réglages, centre de contrôle |
| `deck_ui_misc_10.wav` | `KeyboardFocus` | Réservé au focus du clavier virtuel (identique octet pour octet à `navigation`) |
| `deck_ui_typing.wav` | `Typing` | Saisie de caractères dans le clavier virtuel |
| `deck_ui_default_activation_and_confirmation_or_ok.wav` | `Confirm` | Validation, choix d'une option, bascule d'un réglage |
| `deck_ui_launch_game.wav` | `Launch` | Lancement d'un jeu |
| `deck_ui_out_of_game_detail.wav` | `Cancel` | Retour, annulation, refus (jeu en cours), sortie de l'écran de lancement |
| `deck_ui_hide_back_modal.wav` | `CloseOptionMenu` | Fermeture d'un menu d'options, d'un popover ou d'un panneau |
| `deck_ui_into_game_detail.wav` | `DialogNeutral` | Information neutre, fiche d'un jeu, vérification des mises à jour |
| `deck_ui_show_modal.wav` | `OpenOptionMenu`, `OpenControlCenter` | Ouverture d'un menu d'options / popover et du centre de contrôle |
| `controlecenter ferme.wav` | `CloseControlCenter` | Fermeture du centre de contrôle |
| `deck_ui_side_menu_fly_in.wav` | `ChangePanelAlt` | Ouverture d'une section de réglages ou d'un panneau latéral |
| `deck_ui_tab_transition_01.wav` | `ChangePanel` | Changement d'onglet par clic |
| `deck_ui_bumper_end.wav` | `TabNext` | Onglet suivant (gâchette droite / E / Page suivante) |
| `deck_ui_bumper_end_02.wav` | `TabPrev` | Onglet précédent (gâchette gauche / Q / Page précédente) |
| `deck_ui_achievement_toast.wav` | `AchievementToast` | Installation d'un jeu terminée avec succès |
| `deck_ui_message_toast.wav` | `Notification` | Toasts et notifications système (`Logged in to Z OS`, téléchargements…) |
| `deck_ui_switch_toggle_on.wav` | `SwitchOn` | Interrupteur activé, réveil de veille |
| `deck_ui_switch_toggle_off.wav` | `SwitchOff` | Interrupteur désactivé, mise en veille |
| `deck_ui_slider_up.wav` | `SliderUp` | Filtre ou option précédente (curseur vers le haut) |
| `deck_ui_slider_down.wav` | `SliderDown` | Tri suivant, filtre ou option suivante (curseur vers le bas) |

## Remarques sur le pack

- Le pack contient plusieurs enregistrements identiques sous des noms différents :
  `default_activation…`, `into_game_detail` et `launch_game` ont le même contenu ;
  `hide_back_modal` et `out_of_game_detail` aussi ; `misc_10` et `navigation` aussi.
  Les fichiers sont conservés séparément pour que chaque action garde sa variante dédiée.
- `deck_ui_misc_10.wav` et `deck_ui_typing.wav` sont embarqués et prêts pour le clavier
  virtuel (`keyboard.rs`) ; l'écran console actuel n'affiche pas encore de saisie de texte.
