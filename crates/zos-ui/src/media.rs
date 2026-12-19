//! Chargement et rendu locaux des médias d'un jeu : héros large, icône 1:1 et logo.
//!
//! Aucun réseau, aucune API externe : seuls des fichiers locaux sont décodés, en tâche de fond,
//! à la demande (uniquement quand un élément devient visible). Chaque rendu retombe proprement
//! sur le placeholder procédural de l'interface si le chemin est absent ou illisible.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, Painter, Pos2, Rect, TextureHandle, TextureOptions,
    Vec2,
};
use image::imageops::{self, FilterType};
use image::RgbaImage;

use crate::art;

/// Largeur maximale de la texture principale du héros (écran cible 1280×720).
const HERO_MAIN_WIDTH: u32 = 1280;
/// Taille de la texture de réflexion, floutée sur le CPU puis agrandie en douceur par le GPU.
const HERO_REFLECTION_SIZE: (u32, u32) = (320, 180);
/// Taille de la texture d'icône carrée.
const ICON_SIZE: u32 = 384;
/// Plus grande dimension de la texture de logo.
const LOGO_MAX_SIZE: u32 = 512;
/// `mask-image: linear-gradient(to bottom, #000 72%, transparent 100%)`.
const HERO_MASK_FADE_START: f32 = 0.72;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum MediaKind {
    Hero,
    Icon,
    Logo,
}

#[derive(Clone)]
pub struct HeroTexture {
    pub main: TextureHandle,
    pub reflection: TextureHandle,
    /// Ratio largeur / hauteur de l'image source (16:9, 1600×650, 1920×620, 3840×1240…).
    pub aspect: f32,
}

#[derive(Clone)]
pub struct ImageTexture {
    pub texture: TextureHandle,
    /// Ratio largeur / hauteur de l'image source.
    pub aspect: f32,
}

enum Payload {
    Hero {
        main: ColorImage,
        aspect: f32,
        reflection: ColorImage,
    },
    Image {
        image: ColorImage,
        aspect: f32,
    },
}

struct DecodeJob {
    ctx: egui::Context,
    path: &'static str,
    kind: MediaKind,
}

struct DecodeResult {
    key: (MediaKind, &'static str),
    payload: Result<Payload, String>,
}

enum Slot {
    Pending,
    Hero(HeroTexture),
    Image(ImageTexture),
    Failed,
}

/// État de chargement d'un héros : prêt, en cours de décodage ou indisponible.
pub enum HeroState {
    Ready(HeroTexture),
    Pending,
    Unavailable,
}

/// Cache de textures alimenté par un unique décodeur de fond (mémoire maîtrisée).
pub struct MediaStore {
    slots: HashMap<(MediaKind, &'static str), Slot>,
    jobs: Option<Sender<DecodeJob>>,
    results: Receiver<DecodeResult>,
}

impl Default for MediaStore {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaStore {
    pub fn new() -> Self {
        let (job_tx, job_rx) = mpsc::channel::<DecodeJob>();
        let (result_tx, result_rx) = mpsc::channel::<DecodeResult>();
        let spawned = std::thread::Builder::new()
            .name("zos-media-decode".to_owned())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    let payload = decode_payload(job.path, job.kind);
                    let _ = result_tx.send(DecodeResult {
                        key: (job.kind, job.path),
                        payload,
                    });
                    job.ctx.request_repaint();
                }
            })
            .is_ok();
        Self {
            slots: HashMap::new(),
            jobs: if spawned { Some(job_tx) } else { None },
            results: result_rx,
        }
    }

    /// Convertit les décodages terminés en textures GPU. À appeler à chaque frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(result) = self.results.try_recv() {
            let slot = match result.payload {
                Ok(Payload::Hero {
                    main,
                    aspect,
                    reflection,
                }) => {
                    let label = result.key.1;
                    let main = ctx.load_texture(
                        format!("zos-hero-main:{label}"),
                        main,
                        TextureOptions::LINEAR,
                    );
                    let reflection = ctx.load_texture(
                        format!("zos-hero-reflection:{label}"),
                        reflection,
                        TextureOptions::LINEAR,
                    );
                    Slot::Hero(HeroTexture {
                        main,
                        reflection,
                        aspect,
                    })
                }
                Ok(Payload::Image { image, aspect }) => {
                    let label = result.key.1;
                    let texture = ctx.load_texture(
                        format!("zos-media-image:{label}"),
                        image,
                        TextureOptions::LINEAR,
                    );
                    Slot::Image(ImageTexture { texture, aspect })
                }
                Err(error) => {
                    eprintln!(
                        "Z-G OS UI : média local ignoré ({}) : {error}",
                        result.key.1
                    );
                    Slot::Failed
                }
            };
            self.slots.insert(result.key, slot);
        }
    }

    fn ensure(
        &mut self,
        ctx: &egui::Context,
        path: &'static str,
        kind: MediaKind,
    ) -> Option<&Slot> {
        self.poll(ctx);
        let key = (kind, path);
        if let std::collections::hash_map::Entry::Vacant(entry) = self.slots.entry(key) {
            let mut failed = false;
            if let Some(jobs) = &self.jobs {
                if jobs
                    .send(DecodeJob {
                        ctx: ctx.clone(),
                        path,
                        kind,
                    })
                    .is_err()
                {
                    failed = true;
                }
            } else {
                failed = true;
            }
            entry.insert(if failed { Slot::Failed } else { Slot::Pending });
        }
        self.slots.get(&key)
    }

    /// Charge (paresseusement) et renvoie le héros large s'il est prêt.
    pub fn hero(&mut self, ctx: &egui::Context, path: &'static str) -> Option<HeroTexture> {
        match self.hero_state(ctx, path) {
            HeroState::Ready(hero) => Some(hero),
            HeroState::Pending | HeroState::Unavailable => None,
        }
    }

    /// État détaillé du héros, pour suspendre un fondu tant que la nouvelle image n'est pas prête.
    pub fn hero_state(&mut self, ctx: &egui::Context, path: &'static str) -> HeroState {
        match self.ensure(ctx, path, MediaKind::Hero) {
            Some(Slot::Hero(hero)) => HeroState::Ready(hero.clone()),
            Some(Slot::Pending) => HeroState::Pending,
            _ => HeroState::Unavailable,
        }
    }

    /// Charge (paresseusement) et renvoie l'icône carrée si elle est prête.
    pub fn icon(&mut self, ctx: &egui::Context, path: &'static str) -> Option<ImageTexture> {
        match self.ensure(ctx, path, MediaKind::Icon) {
            Some(Slot::Image(icon)) => Some(icon.clone()),
            _ => None,
        }
    }

    /// Charge (paresseusement) et renvoie le logo PNG transparent s'il est prêt.
    pub fn logo(&mut self, ctx: &egui::Context, path: &'static str) -> Option<ImageTexture> {
        match self.ensure(ctx, path, MediaKind::Logo) {
            Some(Slot::Image(logo)) => Some(logo.clone()),
            _ => None,
        }
    }
}

/// Plus grand rectangle 16:9 centré dans `bounds` : le conteneur du héros ne se déforme jamais.
pub fn fit_16_9(bounds: Rect) -> Rect {
    const ASPECT: f32 = 16.0 / 9.0;
    let (width, height) = if bounds.width() / bounds.height().max(1.0) > ASPECT {
        (bounds.height() * ASPECT, bounds.height())
    } else {
        (bounds.width(), bounds.width() / ASPECT)
    };
    Rect::from_center_size(bounds.center(), Vec2::new(width, height))
}

const UV_FULL: Rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));

/// Dégradé sombre bas du héros pour la lisibilité du titre, du logo et des contrôles.
fn paint_bottom_overlay(painter: &Painter, rect: Rect, opacity: f32) {
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }
    let scaled = |color: Color32| {
        Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (color.a() as f32 * opacity).round().clamp(0.0, 255.0) as u8,
        )
    };
    let stop = |y: f32| rect.top() + rect.height() * y;
    let stops: [(f32, Color32); 5] = [
        (0.0, Color32::TRANSPARENT),
        (0.40, Color32::TRANSPARENT),
        (0.62, Color32::from_rgba_unmultiplied(5, 7, 12, 92)),
        (0.82, Color32::from_rgba_unmultiplied(5, 7, 12, 185)),
        (1.0, Color32::from_rgba_unmultiplied(5, 7, 12, 235)),
    ];
    for pair in stops.windows(2) {
        let band = Rect::from_min_max(
            Pos2::new(rect.left(), stop(pair[0].0)),
            Pos2::new(rect.right(), stop(pair[1].0)),
        );
        art::gradient_vertical(painter, band, scaled(pair[0].1), scaled(pair[1].1));
    }
}

/// Peint les deux couches d'un héros (réflexion + image principale masquée) avec opacité.
fn paint_hero_layers(
    clip: &Painter,
    container: Rect,
    hero: &HeroTexture,
    alpha: f32,
    reflection: bool,
) {
    if alpha <= 0.0 {
        return;
    }
    let tint = Color32::from_rgba_unmultiplied(255, 255, 255, (alpha * 255.0).round() as u8);
    if reflection {
        // Couche de réflexion derrière : même image inversée, zoom 1.12, flou/bruit déjà calculés.
        let _ = clip.image(hero.reflection.id(), container, UV_FULL, tint);
    }

    // Image principale : largeur 100 %, hauteur automatique, donc aucun rognage des bandeaux
    // ultra-larges. Le masque alpha en fondu est déjà intégré à la texture.
    let main_height = (container.width() / hero.aspect.max(0.01)).max(1.0);
    let main_rect = Rect::from_min_size(container.min, Vec2::new(container.width(), main_height));
    let _ = clip.image(hero.main.id(), main_rect, UV_FULL, tint);
}

/// Composant Hero 16:9 :
/// - conteneur strictement 16:9, fond sombre, `overflow: hidden` ;
/// - réflexion floue inversée derrière ;
/// - image principale en haut (`width: 100%; height: auto`) avec fondu bas à 72 % ;
/// - overlay dégradé sombre en bas.
///
/// Une image 16:9 remplit tout le conteneur ; un bandeau ultra-large (format par défaut,
/// ex. 1920×620 ou 3840×1240) laisse apparaître la réflexion dans la partie basse.
pub fn paint_hero(painter: &Painter, bounds: Rect, hero: &HeroTexture, reflection: bool) {
    let container = fit_16_9(bounds);
    if container.width() <= 0.0 || container.height() <= 0.0 {
        return;
    }
    painter.rect_filled(container, CornerRadius::ZERO, Color32::from_rgb(5, 7, 12));
    let clip = painter.with_clip_rect(container);
    paint_hero_layers(&clip, container, hero, 1.0, reflection);
    paint_bottom_overlay(&clip, container, 1.0);
}

/// Fondu enchaîné entre deux héros : l'ancien reste dessous, le nouveau monte en opacité
/// (`mix` 0 → 1). L'overlay sombre n'est peint qu'une fois, sans double assombrissement.
pub fn paint_hero_crossfade(
    painter: &Painter,
    bounds: Rect,
    previous: Option<&HeroTexture>,
    current: &HeroTexture,
    mix: f32,
    reflection: bool,
) {
    let container = fit_16_9(bounds);
    if container.width() <= 0.0 || container.height() <= 0.0 {
        return;
    }
    let mix = mix.clamp(0.0, 1.0);
    painter.rect_filled(container, CornerRadius::ZERO, Color32::from_rgb(5, 7, 12));
    let clip = painter.with_clip_rect(container);
    if let Some(previous) = previous {
        if mix < 1.0 {
            paint_hero_layers(&clip, container, previous, 1.0, reflection);
        }
        if mix > 0.0 {
            paint_hero_layers(&clip, container, current, mix, reflection);
        }
    } else {
        paint_hero_layers(&clip, container, current, 1.0, reflection);
    }
    paint_bottom_overlay(&clip, container, 1.0);
}

/// Variante en opacité, utilisée pour un fondu entre un héros et le fond procédural de repli.
pub fn paint_hero_alpha(
    painter: &Painter,
    bounds: Rect,
    hero: &HeroTexture,
    alpha: f32,
    reflection: bool,
) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let container = fit_16_9(bounds);
    if container.width() <= 0.0 || container.height() <= 0.0 {
        return;
    }
    let a8 = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    painter.rect_filled(
        container,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(5, 7, 12, a8),
    );
    let clip = painter.with_clip_rect(container);
    paint_hero_layers(&clip, container, hero, alpha, reflection);
    paint_bottom_overlay(&clip, container, alpha);
}

/// Voile sombre en haut de l'écran pour garder la barre de navigation lisible sur les héros clairs.
pub fn paint_top_scrim(painter: &Painter, bounds: Rect) {
    let band = Rect::from_min_max(
        bounds.min,
        Pos2::new(bounds.max.x, bounds.top() + bounds.height() * 0.22),
    );
    art::gradient_vertical(
        painter,
        band,
        Color32::from_rgba_unmultiplied(4, 6, 11, 150),
        Color32::TRANSPARENT,
    );
}

/// Assombrit un héros derrière les vues secondaires (Bibliothèque / Réglages).
pub fn paint_hero_dim(painter: &Painter, bounds: Rect) {
    let container = fit_16_9(bounds);
    painter.rect_filled(
        container,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(4, 6, 11, 120),
    );
}

/// Icône 1:1 avec coins arrondis, équivalent de `aspect-ratio: 1/1; object-fit: cover`.
pub fn paint_icon_rounded(painter: &Painter, rect: Rect, radius: f32, icon: &ImageTexture) {
    let rounded = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
    let shape = egui::epaint::RectShape::filled(rect, rounded, Color32::WHITE)
        .with_texture(icon.texture.id(), UV_FULL);
    painter.add(shape);
}

/// Voile bas des cartes de bibliothèque (équivalent du `footer: true` procédural).
pub fn paint_card_footer_shade(painter: &Painter, rect: Rect, radius: f32) {
    let footer_height = (rect.height() * 0.36).max(44.0);
    art::rounded_gradient(painter, rect, radius, 8, |pos| {
        let from_bottom = rect.bottom() - pos.y;
        if from_bottom < footer_height {
            let alpha = ((1.0 - from_bottom / footer_height) * 0.90 * 255.0).round() as u8;
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha)
        } else {
            Color32::TRANSPARENT
        }
    });
}

/// Logo PNG transparent : contenu dans `area`, aligné à gauche et centré verticalement.
pub fn paint_logo_fit(painter: &Painter, area: Rect, logo: &ImageTexture) {
    let aspect = logo.aspect.max(0.01);
    let width = area.width().min(area.height() * aspect);
    let height = width / aspect;
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let rect = Rect::from_min_size(
        Pos2::new(area.left(), area.center().y - height * 0.5),
        Vec2::new(width, height),
    );
    let _ = painter.image(logo.texture.id(), rect, UV_FULL, Color32::WHITE);
}

fn resolve_media_path(input: &str) -> Result<PathBuf, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("chemin vide".to_owned());
    }
    let lowered = trimmed.to_ascii_lowercase();
    if lowered.starts_with("http://")
        || lowered.starts_with("https://")
        || lowered.starts_with("data:")
    {
        return Err("source distante non chargée (mode local hors ligne)".to_owned());
    }
    let raw = trimmed.strip_prefix("file://").unwrap_or(trimmed);
    let path = Path::new(raw);
    if path.is_absolute() {
        return if path.is_file() {
            Ok(path.to_path_buf())
        } else {
            Err(format!("fichier introuvable : {}", path.display()))
        };
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("ZOS_MEDIA_DIR") {
        if !dir.trim().is_empty() {
            candidates.push(PathBuf::from(dir).join(path));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(home).join("artwork").join(path));
    }
    candidates.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/media")
            .join(path),
    );
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(path));
        candidates.push(cwd.join("artwork").join(path));
    }
    for candidate in &candidates {
        if candidate.is_file() {
            return Ok(candidate.clone());
        }
    }
    Err(format!("fichier introuvable : {trimmed}"))
}

fn decode_payload(path: &str, kind: MediaKind) -> Result<Payload, String> {
    let resolved = resolve_media_path(path)?;
    let reader = image::ImageReader::open(&resolved)
        .map_err(|error| format!("{} : {error}", resolved.display()))?
        .with_guessed_format()
        .map_err(|error| format!("{} : {error}", resolved.display()))?;
    let decoded = reader
        .decode()
        .map_err(|error| format!("{} : {error}", resolved.display()))?
        .to_rgba8();
    if decoded.width() == 0 || decoded.height() == 0 {
        return Err(format!("{} : image vide", resolved.display()));
    }
    match kind {
        MediaKind::Hero => build_hero(&decoded),
        MediaKind::Icon => build_icon(&decoded),
        MediaKind::Logo => build_logo(&decoded),
    }
}

/// Rognage centré « object-fit: cover » avec zoom optionnel puis redimensionnement.
fn cover_resize(
    src: &RgbaImage,
    dst_w: u32,
    dst_h: u32,
    zoom: f32,
    filter: FilterType,
) -> RgbaImage {
    let (sw, sh) = (src.width() as f32, src.height() as f32);
    let target_aspect = dst_w as f32 / dst_h as f32;
    let src_aspect = sw / sh;
    let (base_w, base_h) = if src_aspect > target_aspect {
        (sh * target_aspect, sh)
    } else {
        (sw, sw / target_aspect)
    };
    let zoom = zoom.max(1.0);
    let crop_w = (base_w / zoom).clamp(1.0, sw);
    let crop_h = (base_h / zoom).clamp(1.0, sh);
    let x = ((sw - crop_w) * 0.5)
        .round()
        .clamp(0.0, (sw - crop_w).max(0.0)) as u32;
    let y = ((sh - crop_h) * 0.5)
        .round()
        .clamp(0.0, (sh - crop_h).max(0.0)) as u32;
    let w = (crop_w.round() as u32).clamp(1, src.width().saturating_sub(x).max(1));
    let h = (crop_h.round() as u32).clamp(1, src.height().saturating_sub(y).max(1));
    let cropped = imageops::crop_imm(src, x, y, w, h).to_image();
    if w == dst_w && h == dst_h {
        cropped
    } else {
        imageops::resize(&cropped, dst_w, dst_h, filter)
    }
}

fn build_icon(src: &RgbaImage) -> Result<Payload, String> {
    let icon = cover_resize(src, ICON_SIZE, ICON_SIZE, 1.0, FilterType::CatmullRom);
    Ok(Payload::Image {
        image: rgba_to_color_image(&icon),
        aspect: 1.0,
    })
}

fn build_logo(src: &RgbaImage) -> Result<Payload, String> {
    let (sw, sh) = (src.width(), src.height());
    let aspect = sw as f32 / sh as f32;
    let largest = sw.max(sh);
    let rendered = if largest > LOGO_MAX_SIZE {
        let scale = LOGO_MAX_SIZE as f32 / largest as f32;
        let w = ((sw as f32 * scale).round() as u32).max(1);
        let h = ((sh as f32 * scale).round() as u32).max(1);
        imageops::resize(src, w, h, FilterType::CatmullRom)
    } else {
        src.clone()
    };
    Ok(Payload::Image {
        image: rgba_to_color_image(&rendered),
        aspect,
    })
}

fn build_hero(src: &RgbaImage) -> Result<Payload, String> {
    let (sw, sh) = (src.width(), src.height());
    let aspect = sw as f32 / sh as f32;
    let target_w = sw.clamp(1, HERO_MAIN_WIDTH);
    let target_h = ((target_w as f32 / aspect).round() as u32).max(1);
    let main_img = if target_w == sw && target_h == sh {
        src.clone()
    } else {
        imageops::resize(src, target_w, target_h, FilterType::Triangle)
    };

    // Masque de fondu bas identique à `mask-image: linear-gradient(to bottom, #000 72%, transparent 100%)`.
    let mut pixels = Vec::with_capacity((target_w * target_h) as usize);
    let span = target_h.saturating_sub(1).max(1) as f32;
    for y in 0..target_h {
        let fy = y as f32 / span;
        let mask = hero_mask(fy);
        for x in 0..target_w {
            let p = main_img.get_pixel(x, y);
            let alpha = (p[3] as f32 * mask).round().clamp(0.0, 255.0) as u8;
            pixels.push(Color32::from_rgba_unmultiplied(p[0], p[1], p[2], alpha));
        }
    }
    let main = ColorImage::new([target_w as usize, target_h as usize], pixels);
    let reflection = build_reflection(src);
    Ok(Payload::Hero {
        main,
        aspect,
        reflection,
    })
}

fn hero_mask(y: f32) -> f32 {
    if y <= HERO_MASK_FADE_START {
        1.0
    } else if y >= 1.0 {
        0.0
    } else {
        1.0 - (y - HERO_MASK_FADE_START) / (1.0 - HERO_MASK_FADE_START)
    }
}

/// Réflexion du héros : `scaleY(-1) scale(1.12)`, `blur(28px) brightness(0.6) saturate(1.2)`.
fn build_reflection(src: &RgbaImage) -> ColorImage {
    let (rw, rh) = HERO_REFLECTION_SIZE;
    // Le zoom 1.12 est appliqué au cadrage ; la texture de réflexion remplit le conteneur.
    let resized = cover_resize(src, rw, rh, 1.12, FilterType::Triangle);
    let count = (rw * rh) as usize;
    let mut rgb = vec![[0.0f32; 3]; count];
    for y in 0..rh {
        for x in 0..rw {
            let p = resized.get_pixel(x, rh - 1 - y);
            let alpha = p[3] as f32 / 255.0;
            // Composition sur le fond sombre du conteneur (#05070c).
            let r = 5.0 * (1.0 - alpha) + p[0] as f32 * alpha;
            let g = 7.0 * (1.0 - alpha) + p[1] as f32 * alpha;
            let b = 12.0 * (1.0 - alpha) + p[2] as f32 * alpha;
            rgb[(y * rw + x) as usize] = adjust_reflection_color(r, g, b);
        }
    }
    // Flou 28 px à l'échelle 1280 → rayon 7 px sur la texture 320 px, deux passes.
    let radius = ((HERO_REFLECTION_SIZE.0 as f32 / 1280.0) * 28.0).round() as usize;
    for _ in 0..2 {
        rgb = box_blur_rgb(&rgb, rw as usize, rh as usize, radius.max(1));
    }
    let pixels = rgb
        .into_iter()
        .map(|[r, g, b]| {
            Color32::from_rgb(
                r.round().clamp(0.0, 255.0) as u8,
                g.round().clamp(0.0, 255.0) as u8,
                b.round().clamp(0.0, 255.0) as u8,
            )
        })
        .collect();
    ColorImage::new([rw as usize, rh as usize], pixels)
}

/// `brightness(0.6) saturate(1.2)` : luminance Rec.709 puis gain de saturation et luminosité.
fn adjust_reflection_color(r: f32, g: f32, b: f32) -> [f32; 3] {
    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let saturation = 1.2;
    let brightness = 0.6;
    [
        ((luma + (r - luma) * saturation) * brightness).clamp(0.0, 255.0),
        ((luma + (g - luma) * saturation) * brightness).clamp(0.0, 255.0),
        ((luma + (b - luma) * saturation) * brightness).clamp(0.0, 255.0),
    ]
}

fn box_blur_rgb(src: &[[f32; 3]], width: usize, height: usize, radius: usize) -> Vec<[f32; 3]> {
    let mut horizontal = vec![[0.0f32; 3]; width * height];
    let mut prefix = vec![[0.0f32; 3]; width.max(height) + 1];
    for y in 0..height {
        let row = &src[y * width..(y + 1) * width];
        prefix[0] = [0.0; 3];
        for x in 0..width {
            prefix[x + 1] = [
                prefix[x][0] + row[x][0],
                prefix[x][1] + row[x][1],
                prefix[x][2] + row[x][2],
            ];
        }
        for x in 0..width {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(width);
            let n = (hi - lo) as f32;
            let sum = [
                prefix[hi][0] - prefix[lo][0],
                prefix[hi][1] - prefix[lo][1],
                prefix[hi][2] - prefix[lo][2],
            ];
            horizontal[y * width + x] = [sum[0] / n, sum[1] / n, sum[2] / n];
        }
    }

    let mut output = vec![[0.0f32; 3]; width * height];
    for x in 0..width {
        prefix[0] = [0.0; 3];
        for y in 0..height {
            let c = horizontal[y * width + x];
            prefix[y + 1] = [
                prefix[y][0] + c[0],
                prefix[y][1] + c[1],
                prefix[y][2] + c[2],
            ];
        }
        for y in 0..height {
            let lo = y.saturating_sub(radius);
            let hi = (y + radius + 1).min(height);
            let n = (hi - lo) as f32;
            output[y * width + x] = [
                (prefix[hi][0] - prefix[lo][0]) / n,
                (prefix[hi][1] - prefix[lo][1]) / n,
                (prefix[hi][2] - prefix[lo][2]) / n,
            ];
        }
    }
    output
}

fn rgba_to_color_image(image: &RgbaImage) -> ColorImage {
    let (width, height) = image.dimensions();
    let pixels = image
        .pixels()
        .map(|p| Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
        .collect();
    ColorImage::new([width as usize, height as usize], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conteneur_hero_strictement_16_9() {
        let rect = fit_16_9(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 900.0)));
        assert!((rect.width() / rect.height() - 16.0 / 9.0).abs() < 1e-4);
        assert!(rect.width() <= 1280.0 && rect.height() <= 900.0);
    }

    #[test]
    fn tous_les_heros_fondent_vers_leur_reflexion_en_bas() {
        assert_eq!(hero_mask(1.0), 0.0);
        assert_eq!(hero_mask(0.72), 1.0);
        assert!((hero_mask(0.86) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn sources_distantes_refusees_sans_reseau() {
        assert!(resolve_media_path("https://example.invalid/hero.png").is_err());
        assert!(resolve_media_path("").is_err());
    }

    #[test]
    fn reflexion_inversee_floutee_et_assombrie() {
        let mut src = RgbaImage::new(64, 32);
        for (x, _y, p) in src.enumerate_pixels_mut() {
            *p = if x < 32 {
                image::Rgba([200, 40, 40, 255])
            } else {
                image::Rgba([40, 40, 200, 255])
            };
        }
        let reflection = build_reflection(&src);
        let [w, h] = reflection.size;
        assert_eq!(
            (w, h),
            (
                HERO_REFLECTION_SIZE.0 as usize,
                HERO_REFLECTION_SIZE.1 as usize
            )
        );
        let pixels = reflection.pixels;
        // L'image est inversée verticalement (scaleY(-1)) : gauche rouge, droite bleue.
        let left = pixels[h / 2 * w + 2];
        let right = pixels[h / 2 * w + w - 3];
        assert!(left.r() > left.b());
        assert!(right.b() > right.r());
        // Assombri par brightness(0.6) : jamais au-dessus de ~153.
        assert!(pixels
            .iter()
            .all(|p| p.r() <= 160 && p.g() <= 160 && p.b() <= 160));
    }

    #[test]
    fn repli_sur_chemin_absent() {
        assert!(resolve_media_path("fichier-qui-nexiste-pas-xyz.png").is_err());
    }
}
