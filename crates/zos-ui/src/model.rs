//! Modèles de données du concept. Données de démonstration, aucun appel à Lutris.

/// Onglets du concept HTML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Games,
    Media,
    Settings,
}

impl Tab {
    /// Onglets de la barre supérieure : la bibliothèque de jeux est une application à part,
    /// ouverte depuis son icône sur l'accueil, et les réglages s'ouvrent par l'engrenage.
    pub const ALL: [Tab; 2] = [Tab::Games, Tab::Media];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Games => "Jeux",
            Tab::Media => "Média",
            Tab::Settings => "Réglages",
        }
    }

    pub fn next(self) -> Self {
        let index = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let index = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(index + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// Calques superposés du concept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Boot,
    Welcome,
    Home,
    Control,
    /// Mise en veille de la console : écran noir, reprise sur n'importe quelle action.
    Standby,
    /// Application « Bibliothèque de jeux » (plein écran, ouverte depuis l'accueil).
    Library,
    /// Écran « Fermeture du jeu ou de l'application… » avec barre de progression.
    Closing,
    Launch,
    Drawer,
}

/// Palette d'une jaquette générée procéduralement dans le concept HTML.
#[derive(Debug, Clone, Copy)]
pub struct ArtStyle {
    pub c1: &'static str,
    pub c2: &'static str,
    pub c3: &'static str,
    pub accent: &'static str,
    pub seed: f32,
}

/// Contrat média local d'un jeu : chaque champ est optionnel et pointe vers un fichier local
/// (chemin absolu ou nom relatif au dossier `artwork/`). Aucun appel réseau n'est effectué.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MediaImages {
    /// Icône carrée 1:1 (ex. 512×512 ou 1024×1024), rendue en `object-fit: cover`.
    pub icon: Option<&'static str>,
    /// Héros large : 16:9 (1920×1080…) ou bandeau ultra-large, format par défaut
    /// (1600×650, 1920×620, 3840×1240…).
    pub hero: Option<&'static str>,
    /// Logo PNG transparent superposable au-dessus du fond.
    pub logo: Option<&'static str>,
}

impl MediaImages {
    pub const NONE: Self = Self {
        icon: None,
        hero: None,
        logo: None,
    };

    pub const fn new(
        icon: Option<&'static str>,
        hero: Option<&'static str>,
        logo: Option<&'static str>,
    ) -> Self {
        Self { icon, hero, logo }
    }
}

/// Jeu de démonstration.
#[derive(Debug, Clone, Copy)]
pub struct GameEntry {
    pub id: &'static str,
    pub title: &'static str,
    pub mono: &'static str,
    pub tag: &'static str,
    pub runner: &'static str,
    pub installed: bool,
    pub hours: &'static str,
    pub art: ArtStyle,
    pub media: MediaImages,
}

/// Média de démonstration.
#[derive(Debug, Clone, Copy)]
pub struct MediaEntry {
    pub id: &'static str,
    pub title: &'static str,
    pub mono: &'static str,
    pub tag: &'static str,
    pub runner: &'static str,
    pub art: ArtStyle,
    /// Médias locaux optionnels de l'application (icône 1:1, héros large, logo).
    pub media: MediaImages,
}

pub const GAMES: &[GameEntry] = &[
    GameEntry {
        id: "ace8",
        title: "Ace Combat 8: Wings of Theve",
        mono: "AC8",
        tag: "Combat aérien • DX12",
        runner: "proton-experimental",
        media: MediaImages::new(
            Some("icone Ace Combat 8: Wings of Theve.png"),
            Some("heroes Ace Combat 8: Wings of Theve.png"),
            None,
        ),
        installed: true,
        hours: "12.4 h",
        art: ArtStyle {
            c1: "#0a1622",
            c2: "#1e3a5f",
            c3: "#080b12",
            accent: "#38bdf8",
            seed: 0.7,
        },
    },
    GameEntry {
        id: "gta5",
        title: "Grand Theft Auto V",
        mono: "GTA V",
        tag: "Action • Monde ouvert",
        runner: "proton-experimental",
        media: MediaImages::new(Some("icone gta5.png"), Some("heore gta 5.png"), None),
        installed: true,
        hours: "84.2 h",
        art: ArtStyle {
            c1: "#0b1c17",
            c2: "#166534",
            c3: "#0a1018",
            accent: "#4ade80",
            seed: 1.4,
        },
    },
    GameEntry {
        id: "gtasa",
        title: "Grand Theft Auto: San Andreas",
        mono: "GTA SA",
        tag: "Action • Classique",
        runner: "wine-ge-8-26",
        media: MediaImages::new(Some("icone gta sa.png"), Some("heroes gta sa.png"), None),
        installed: true,
        hours: "31.7 h",
        art: ArtStyle {
            c1: "#1a1408",
            c2: "#4d3d15",
            c3: "#120e08",
            accent: "#facc15",
            seed: 2.1,
        },
    },
    GameEntry {
        id: "minecraft",
        title: "Minecraft",
        mono: "MC",
        tag: "Sandbox • Java",
        runner: "linux-native",
        media: MediaImages::new(
            Some("icone minecraft.png"),
            Some("heroesminecraft.png"),
            None,
        ),
        installed: true,
        hours: "120.5 h",
        art: ArtStyle {
            c1: "#0c1b2a",
            c2: "#166534",
            c3: "#0b1320",
            accent: "#4ade80",
            seed: 2.8,
        },
    },
    GameEntry {
        id: "astro",
        title: "Astro's Playroom",
        mono: "ASTRO",
        tag: "Plateforme • PS5",
        runner: "linux-native",
        installed: true,
        media: MediaImages::NONE,
        hours: "14.2 h",
        art: ArtStyle {
            c1: "#07142b",
            c2: "#1d4ed8",
            c3: "#09111e",
            accent: "#60a5fa",
            seed: 0.4,
        },
    },
    GameEntry {
        id: "sm2",
        title: "Marvel's Spider-Man 2",
        mono: "SM2",
        tag: "Action • VKD3D",
        runner: "proton-experimental",
        installed: true,
        media: MediaImages::NONE,
        hours: "38.5 h",
        art: ArtStyle {
            c1: "#1f080d",
            c2: "#7f1d1d",
            c3: "#0b1324",
            accent: "#f43f5e",
            seed: 1.1,
        },
    },
    GameEntry {
        id: "gowr",
        title: "God of War Ragnarök",
        mono: "GoWR",
        tag: "Aventure • DX12",
        runner: "proton-experimental",
        installed: true,
        media: MediaImages::NONE,
        hours: "52.0 h",
        art: ArtStyle {
            c1: "#091622",
            c2: "#1e3a5f",
            c3: "#111827",
            accent: "#38bdf8",
            seed: 1.8,
        },
    },
    GameEntry {
        id: "got",
        title: "Ghost of Tsushima",
        mono: "GoT",
        tag: "Samouraï • Wine-GE",
        runner: "wine-ge-8-26",
        installed: true,
        media: MediaImages::NONE,
        hours: "44.8 h",
        art: ArtStyle {
            c1: "#18130a",
            c2: "#523a18",
            c3: "#0d131c",
            accent: "#f59e0b",
            seed: 2.5,
        },
    },
    GameEntry {
        id: "hfw",
        title: "Horizon Forbidden West",
        mono: "HFW",
        tag: "Monde Ouvert",
        runner: "proton-experimental",
        installed: true,
        media: MediaImages::NONE,
        hours: "61.4 h",
        art: ArtStyle {
            c1: "#081c1a",
            c2: "#115e59",
            c3: "#171124",
            accent: "#2dd4bf",
            seed: 3.2,
        },
    },
    GameEntry {
        id: "gt7",
        title: "Gran Turismo 7",
        mono: "GT7",
        tag: "Simulation • 60 FPS",
        runner: "wine-ge-8-26",
        installed: true,
        media: MediaImages::NONE,
        hours: "29.1 h",
        art: ArtStyle {
            c1: "#0d111a",
            c2: "#263248",
            c3: "#1a0d12",
            accent: "#93c5fd",
            seed: 3.9,
        },
    },
    GameEntry {
        id: "des",
        title: "Demon's Souls",
        mono: "DeS",
        tag: "Action RPG",
        runner: "wine-ge-8-26",
        installed: false,
        media: MediaImages::NONE,
        hours: "0.0 h",
        art: ArtStyle {
            c1: "#12100d",
            c2: "#3b3222",
            c3: "#090b10",
            accent: "#eab308",
            seed: 4.5,
        },
    },
    GameEntry {
        id: "rcra",
        title: "Ratchet & Clank",
        mono: "R&C",
        tag: "DirectStorage",
        runner: "proton-experimental",
        installed: true,
        media: MediaImages::NONE,
        hours: "19.6 h",
        art: ArtStyle {
            c1: "#190c26",
            c2: "#581c87",
            c3: "#0c1726",
            accent: "#c084fc",
            seed: 5.1,
        },
    },
    GameEntry {
        id: "ret",
        title: "Returnal",
        mono: "RET",
        tag: "Roguelike • Vulkan",
        runner: "proton-experimental",
        installed: true,
        media: MediaImages::NONE,
        hours: "33.7 h",
        art: ArtStyle {
            c1: "#07171c",
            c2: "#155e75",
            c3: "#0a0e17",
            accent: "#22d3ee",
            seed: 5.8,
        },
    },
    GameEntry {
        id: "ff7r",
        title: "Final Fantasy VII Rebirth",
        mono: "FFVII",
        tag: "J-RPG • DX12",
        runner: "proton-experimental",
        installed: false,
        media: MediaImages::NONE,
        hours: "0.0 h",
        art: ArtStyle {
            c1: "#081915",
            c2: "#134e4a",
            c3: "#0c1424",
            accent: "#34d399",
            seed: 6.4,
        },
    },
    GameEntry {
        id: "hd2",
        title: "Helldivers 2",
        mono: "HD2",
        tag: "Coop • Wine-GE",
        runner: "wine-ge-8-26",
        installed: true,
        media: MediaImages::NONE,
        hours: "47.3 h",
        art: ArtStyle {
            c1: "#181509",
            c2: "#423812",
            c3: "#0b0e14",
            accent: "#facc15",
            seed: 7.1,
        },
    },
    GameEntry {
        id: "silksong",
        title: "Hollow Knight: Silksong",
        mono: "HK:S",
        tag: "Natif Linux",
        runner: "linux-native",
        installed: true,
        media: MediaImages::NONE,
        hours: "11.5 h",
        art: ArtStyle {
            c1: "#1f090e",
            c2: "#6b1728",
            c3: "#0a0c12",
            accent: "#fb7185",
            seed: 7.8,
        },
    },
];

pub const MEDIA: &[MediaEntry] = &[
    MediaEntry {
        id: "netflix",
        title: "Netflix",
        mono: "N",
        tag: "Films et séries 4K",
        runner: "linux-native",
        art: ArtStyle {
            c1: "#1a070a",
            c2: "#7f1d1d",
            c3: "#08090d",
            accent: "#ef4444",
            seed: 0.6,
        },
        media: MediaImages::new(Some("netflix icone.png"), Some("netflix heroes.png"), None),
    },
    MediaEntry {
        id: "yt",
        title: "YouTube Leanback",
        mono: "YT",
        tag: "Média 4K",
        runner: "linux-native",
        art: ArtStyle {
            c1: "#21090c",
            c2: "#7f1d1d",
            c3: "#0b0d12",
            accent: "#f87171",
            seed: 3.1,
        },
        media: MediaImages::new(Some("youtube icone.png"), Some("youtube heroes.png"), None),
    },
    MediaEntry {
        id: "spotify",
        title: "Spotify Hi-Fi",
        mono: "SP",
        tag: "Audio Lossless",
        runner: "linux-native",
        art: ArtStyle {
            c1: "#071c12",
            c2: "#14532d",
            c3: "#080c10",
            accent: "#4ade80",
            seed: 4.0,
        },
        media: MediaImages::new(Some("spotify icone.png"), Some("spotifheroe.png"), None),
    },
    MediaEntry {
        id: "jellyfin",
        title: "Jellyfin Home Server",
        mono: "JF",
        tag: "Direct Play 4K",
        runner: "linux-native",
        art: ArtStyle {
            c1: "#0e1026",
            c2: "#312e81",
            c3: "#090c14",
            accent: "#818cf8",
            seed: 1.4,
        },
        media: MediaImages::NONE,
    },
    MediaEntry {
        id: "chiaki",
        title: "Chiaki Remote Play",
        mono: "PS5",
        tag: "1080p 60 FPS",
        runner: "linux-native",
        art: ArtStyle {
            c1: "#07142b",
            c2: "#1d4ed8",
            c3: "#060b14",
            accent: "#60a5fa",
            seed: 2.2,
        },
        media: MediaImages::NONE,
    },
    MediaEntry {
        id: "mpv",
        title: "Lecteur Vidéo mpv",
        mono: "MPV",
        tag: "VA-API GPU",
        runner: "linux-native",
        art: ArtStyle {
            c1: "#141022",
            c2: "#3b2f63",
            c3: "#090b10",
            accent: "#c084fc",
            seed: 4.9,
        },
        media: MediaImages::NONE,
    },
];

pub const SETTINGS_CATEGORIES: &[(&str, &str)] = &[
    ("status", "État système et pont"),
    ("display", "Écran et vidéo"),
    ("sound", "Son"),
    ("accessories", "Accessoires et Manette"),
    ("storage", "Stockage"),
    ("system", "Système"),
];

/// Filtres de la bibliothèque du concept premium.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFilter {
    All,
    Installed,
    Wine,
    Native,
}

impl LibraryFilter {
    pub const ALL: [LibraryFilter; 4] = [
        LibraryFilter::All,
        LibraryFilter::Installed,
        LibraryFilter::Wine,
        LibraryFilter::Native,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LibraryFilter::All => "Votre collection",
            LibraryFilter::Installed => "Installés",
            LibraryFilter::Wine => "Wine / Proton",
            LibraryFilter::Native => "Natif Linux",
        }
    }
}

/// Ordre de tri de la bibliothèque de jeux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibrarySort {
    Recent,
    Alpha,
    Hours,
}

impl LibrarySort {
    pub const ALL: [LibrarySort; 3] = [LibrarySort::Recent, LibrarySort::Alpha, LibrarySort::Hours];

    pub fn label(self) -> &'static str {
        match self {
            LibrarySort::Recent => "Plus récents",
            LibrarySort::Alpha => "A → Z",
            LibrarySort::Hours => "Temps de jeu",
        }
    }

    pub fn next(self) -> Self {
        let index = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }
}

/// Une entrée réglable d'un groupe de réglages.
#[derive(Debug, Clone, Copy)]
pub struct SettingsEntry {
    pub label: &'static str,
    pub value: &'static str,
    pub options: &'static [&'static str],
}

/// Groupe de réglages dans une section.
#[derive(Debug, Clone, Copy)]
pub struct SettingsGroup {
    pub label: &'static str,
    pub entries: &'static [SettingsEntry],
}

/// Section complète du menu Réglages.
#[derive(Debug, Clone, Copy)]
pub struct SettingsSection {
    pub id: &'static str,
    pub label: &'static str,
    pub groups: &'static [SettingsGroup],
}

pub const SETTINGS_SECTIONS: &[SettingsSection] = &[
    SettingsSection {
        id: "guide",
        label: "Guide de l'utilisateur et sécurité",
        groups: &[SettingsGroup {
            label: "Informations système",
            entries: &[
                SettingsEntry {
                    label: "Architecture Shell",
                    value: "Z-G OS (Rust)",
                    options: &[],
                },
                SettingsEntry {
                    label: "Compositeur actif",
                    value: "Gamescope Wayland",
                    options: &[],
                },
                SettingsEntry {
                    label: "Micro-Pont Lutris",
                    value: "NDJSON v2 • pga.db (RO)",
                    options: &[],
                },
            ],
        }],
    },
    SettingsSection {
        id: "accessibility",
        label: "Accessibilité",
        groups: &[SettingsGroup {
            label: "Affichage et son",
            entries: &[
                SettingsEntry {
                    label: "Taille du texte",
                    value: "Standard",
                    options: &["Standard", "Grande", "Très grande"],
                },
                SettingsEntry {
                    label: "Contraste élevé",
                    value: "Désactivé",
                    options: &["Désactivé", "Activé"],
                },
                SettingsEntry {
                    label: "Animations ambiantes",
                    value: "Activées",
                    options: &["Activées", "Réduites"],
                },
            ],
        }],
    },
    SettingsSection {
        id: "network",
        label: "Réseau",
        groups: &[SettingsGroup {
            label: "État de la connexion",
            entries: &[
                SettingsEntry {
                    label: "État Internet",
                    value: "Connecté",
                    options: &["Connecté", "Hors ligne"],
                },
                SettingsEntry {
                    label: "Pont local Lutris 0.5.23",
                    value: "Pipe IPC actif",
                    options: &[],
                },
            ],
        }],
    },
    SettingsSection {
        id: "users",
        label: "Utilisateurs et comptes",
        groups: &[SettingsGroup {
            label: "Compte",
            entries: &[
                SettingsEntry {
                    label: "Utilisateur actif",
                    value: "ZeedeFi",
                    options: &["ZeedeFi", "Invité Console"],
                },
                SettingsEntry {
                    label: "Connexion automatique",
                    value: "Activée",
                    options: &["Activée", "Désactivée"],
                },
            ],
        }],
    },
    SettingsSection {
        id: "family",
        label: "Famille et contrôle parental",
        groups: &[SettingsGroup {
            label: "Restrictions",
            entries: &[SettingsEntry {
                label: "Niveau de restriction",
                value: "Aucune",
                options: &["Aucune", "PEGI 16", "PEGI 12"],
            }],
        }],
    },
    SettingsSection {
        id: "system",
        label: "Système",
        groups: &[
            SettingsGroup {
                label: "Logiciel système",
                entries: &[
                    SettingsEntry {
                        label: "Version",
                        value: "Z-G OS v0.9.4",
                        options: &[],
                    },
                    SettingsEntry {
                        label: "Mise à jour",
                        value: "À jour",
                        options: &[],
                    },
                ],
            },
            SettingsGroup {
                label: "HDMI",
                entries: &[
                    SettingsEntry {
                        label: "Liaison HDMI",
                        value: "Activée",
                        options: &["Activée", "Désactivée"],
                    },
                    SettingsEntry {
                        label: "HDCP",
                        value: "Automatique",
                        options: &["Automatique", "Désactivé"],
                    },
                ],
            },
        ],
    },
];

/// Configuration du tiroir Lutris affichée dans le concept premium.
#[derive(Debug, Clone)]
pub struct DrawerConfig {
    pub runner_index: usize,
    pub dxvk: bool,
    pub vkd3d: bool,
    pub gamemode: bool,
    pub progress: f32,
    pub running: bool,
    /// Ligne focus du tiroir : 0 runner, 1 DXVK, 2 VKD3D, 3 GameMode, 4 action.
    pub focus: usize,
}

impl Default for DrawerConfig {
    fn default() -> Self {
        Self {
            runner_index: 0,
            dxvk: true,
            vkd3d: true,
            gamemode: true,
            progress: 0.0,
            running: false,
            focus: 0,
        }
    }
}

/// Nombre total de lignes réglables (toutes sections confondues) pour l'état des choix.
pub fn settings_choice_count() -> usize {
    SETTINGS_SECTIONS
        .iter()
        .flat_map(|section| section.groups.iter())
        .map(|group| group.entries.len())
        .sum()
}

/// État global du prototype.
#[derive(Debug, Clone)]
pub struct ConsoleState {
    pub tab: Tab,
    pub layer: Layer,
    pub game_index: usize,
    pub media_index: usize,
    pub settings_index: usize,
    pub settings_open: bool,
    pub settings_group_index: usize,
    pub settings_option_index: usize,
    pub settings_focus_right: bool,
    /// Choix courant par ligne de réglage (index dans `options`, 0 = valeur par défaut).
    pub settings_choice: Vec<usize>,
    pub library_filter: LibraryFilter,
    /// Ordre de tri de la grille de la bibliothèque.
    pub library_sort: LibrarySort,
    /// Jeu sélectionné dans la grille de la bibliothèque (index dans `GAMES`).
    pub library_index: usize,
    /// Première rangée visible de la grille (défilement vertical de la bibliothèque).
    pub library_scroll: usize,
    /// Focus sur la rangée de filtres de la bibliothèque (sinon sur la grille).
    pub library_filter_focus: bool,
    /// Focus du carrousel d'accueil sur la tuile « Bibliothèque de jeux ».
    pub library_app_focus: bool,
    /// Jeu actuellement lancé (ouvre « Fermer le jeu » dans son menu d'options).
    pub running_game: Option<usize>,
    pub drawer: DrawerConfig,
    pub clock: String,
    pub muted: bool,
    pub ambient: bool,
    pub status: String,
}

impl Default for ConsoleState {
    fn default() -> Self {
        Self {
            tab: Tab::Games,
            layer: Layer::Boot,
            game_index: 0,
            media_index: 0,
            settings_index: 0,
            settings_open: false,
            settings_group_index: 0,
            settings_option_index: 0,
            settings_focus_right: false,
            settings_choice: vec![0; settings_choice_count()],
            library_filter: LibraryFilter::All,
            library_sort: LibrarySort::Recent,
            library_index: 0,
            library_scroll: 0,
            library_filter_focus: false,
            library_app_focus: false,
            running_game: None,
            drawer: DrawerConfig::default(),
            clock: "12:00".to_owned(),
            muted: false,
            ambient: true,
            status: "Prêt".to_owned(),
        }
    }
}

impl GameEntry {
    pub fn is_native(&self) -> bool {
        self.runner == "linux-native"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onglets_circulaires() {
        assert_eq!(Tab::ALL, [Tab::Games, Tab::Media]);
        assert_eq!(Tab::Games.next(), Tab::Media);
        assert_eq!(Tab::Media.next(), Tab::Games);
        assert_eq!(Tab::Games.prev(), Tab::Media);
        assert_eq!(Tab::Media.prev(), Tab::Games);
    }

    #[test]
    fn donnees_de_demonstration() {
        assert_eq!(GAMES.len(), 16);
        assert_eq!(MEDIA.len(), 6);
        assert_eq!(SETTINGS_CATEGORIES.len(), 6);
    }

    #[test]
    fn contrat_media_optionnel_et_bandeau_large_par_defaut() {
        assert_eq!(MediaImages::NONE.icon, None);
        assert_eq!(MediaImages::NONE.hero, None);
        assert_eq!(MediaImages::NONE.logo, None);
        let ace = &GAMES[0];
        assert!(ace.media.icon.is_some());
        assert!(ace.media.hero.is_some());
        assert!(ace.media.logo.is_none());
        // Applications média dotées d'une icône et d'un héros locaux.
        for id in ["netflix", "yt", "spotify"] {
            let entry = MEDIA.iter().find(|entry| entry.id == id).unwrap();
            assert!(entry.media.icon.is_some(), "{id} sans icône");
            assert!(entry.media.hero.is_some(), "{id} sans héros");
        }
    }
}
