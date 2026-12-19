//! Capture d'écran interne via l'API d'egui, sans outil système ni portail.
//!
//! Activée uniquement par variables d'environnement, pour inspecter le rendu réel dans Gamescope :
//! `ZOS_SHOT=/tmp/opencode/home.ppm ZOS_SHOT_SCENE=home`. Le fichier écrit est un PPM binaire
//! (aucune dépendance d'encodage) ; `ffmpeg` le convertit ensuite en PNG.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;

use eframe::egui::{self, ColorImage};

/// Plan de capture demandé par l'environnement.
pub struct ShotPlan {
    path: PathBuf,
    scene: String,
    warmup_frames: u32,
    requested: bool,
}

impl ShotPlan {
    pub fn from_env() -> Option<Self> {
        let path = std::env::var_os("ZOS_SHOT")?;
        Some(Self {
            path: PathBuf::from(path),
            scene: std::env::var("ZOS_SHOT_SCENE").unwrap_or_else(|_| "home".to_owned()),
            warmup_frames: std::env::var("ZOS_SHOT_WARMUP")
                .ok()
                .and_then(|value| value.parse().ok())
                .unwrap_or(30),
            requested: false,
        })
    }

    pub fn scene(&self) -> &str {
        &self.scene
    }

    /// À appeler avant le dessin de chaque frame : laisse le rendu se stabiliser puis demande
    /// l'image. Aucune boucle continue en dehors de cette fenêtre de quelques frames.
    pub fn tick(&mut self, ctx: &egui::Context) {
        if self.warmup_frames > 0 {
            self.warmup_frames -= 1;
            ctx.request_repaint();
            return;
        }
        if !self.requested {
            self.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        // Garde le rendu actif jusqu'à l'arrivée de l'image.
        ctx.request_repaint();
    }

    /// Écrit l'image si elle est arrivée. Renvoie `true` quand la capture est terminée.
    pub fn drain(&mut self, ctx: &egui::Context) -> bool {
        let image = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        let Some(image) = image else {
            return false;
        };
        match write_ppm(&self.path, &image) {
            Ok(()) => eprintln!("Z-G OS UI : capture écrite dans {}", self.path.display()),
            Err(error) => eprintln!("Z-G OS UI : capture impossible : {error}"),
        }
        true
    }
}

fn write_ppm(path: &PathBuf, image: &ColorImage) -> std::io::Result<()> {
    let [width, height] = image.size;
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    write!(writer, "P6\n{width} {height}\n255\n")?;
    let mut row = Vec::with_capacity(width * 3);
    for line in image.pixels.chunks(width) {
        row.clear();
        for pixel in line {
            row.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b()]);
        }
        writer.write_all(&row)?;
    }
    writer.flush()
}
