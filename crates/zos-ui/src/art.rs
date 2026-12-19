//! Jaquettes et fonds procéduraux : transcription Rust des canvas du concept HTML.
//! Aucun fichier image, aucun réseau.

use std::f32::consts::TAU;

use eframe::egui::epaint::Mesh;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Vec2};

use crate::model::ArtStyle;
use crate::theme;

/// Couleur hexadécimale du concept avec une opacité donnée.
pub fn hex_alpha(hex: &str, alpha: u8) -> Color32 {
    let c = theme::color(hex);
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

/// Quad rempli par interpolation de couleurs aux quatre coins.
pub fn gradient_quad(
    painter: &egui::Painter,
    rect: Rect,
    top_left: Color32,
    top_right: Color32,
    bottom_left: Color32,
    bottom_right: Color32,
) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top_left);
    mesh.colored_vertex(rect.right_top(), top_right);
    mesh.colored_vertex(rect.left_bottom(), bottom_left);
    mesh.colored_vertex(rect.right_bottom(), bottom_right);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 1, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Dégradé vertical simple entre deux couleurs.
pub fn gradient_vertical(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    gradient_quad(painter, rect, top, top, bottom, bottom);
}

/// Halo radial en éventail de triangles (approximation des dégradés radicaux CSS).
pub fn radial_fan(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    inner: Color32,
    outer: Color32,
) {
    if radius <= 0.0 {
        return;
    }
    const SEGMENTS: usize = 56;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, inner);
    for i in 0..=SEGMENTS {
        let angle = i as f32 / SEGMENTS as f32 * TAU;
        let pos = center + Vec2::new(angle.cos(), angle.sin()) * radius;
        mesh.colored_vertex(pos, outer);
    }
    for i in 0..SEGMENTS as u32 {
        mesh.add_triangle(0, 1 + i, 2 + i);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Halo radial composé d'anneaux concentriques : chaque arrêt `(fraction, couleur)` est
/// interpolé linéairement jusqu'au suivant (équivalent d'un `radial-gradient` multi-stops).
pub fn radial_stops(painter: &egui::Painter, center: Pos2, radius: f32, stops: &[(f32, Color32)]) {
    if radius <= 0.0 || stops.len() < 2 {
        return;
    }
    const SEGMENTS: usize = 72;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, stops[0].1);
    for (fraction, color) in stops.iter().skip(1) {
        for s in 0..SEGMENTS {
            let angle = s as f32 / SEGMENTS as f32 * TAU;
            let pos = center + Vec2::new(angle.cos(), angle.sin()) * radius * *fraction;
            mesh.colored_vertex(pos, *color);
        }
    }
    let ring_start = |ring: usize| -> u32 { 1 + (ring as u32 - 1) * SEGMENTS as u32 };
    for s in 0..SEGMENTS as u32 {
        let next = (s + 1) % SEGMENTS as u32;
        let first = ring_start(1);
        mesh.add_triangle(0, first + s, first + next);
    }
    for ring in 2..stops.len() {
        let prev = ring_start(ring - 1);
        let curr = ring_start(ring);
        for s in 0..SEGMENTS as u32 {
            let next = (s + 1) % SEGMENTS as u32;
            let (a, b) = (prev + s, prev + next);
            let (c, d) = (curr + s, curr + next);
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(c, b, d);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Halo du concept : `accent` à ~0.87 au centre, 0.27 à 42 %, transparent au bord.
fn accent_halo(painter: &egui::Painter, center: Pos2, radius: f32, accent: &str) {
    radial_stops(
        painter,
        center,
        radius,
        &[
            (0.0, hex_alpha(accent, 222)),
            (0.42, hex_alpha(accent, 68)),
            (1.0, hex_alpha(accent, 0)),
        ],
    );
}

/// Art de fond du concept : dégradé diagonal + halo + ondes + triangles.
pub fn paint_hero_art(painter: &egui::Painter, rect: Rect, style: ArtStyle, phase: f32) {
    let c1 = theme::color(style.c1);
    let c2 = theme::color(style.c2);
    let c3 = theme::color(style.c3);
    // Interpolation bilinéaire des coins : c1 (0,0) → c2 (0,50 %) → c3 (100 %,100 %).
    let mid = theme::mix(c1, c2, 0.91);
    gradient_quad(painter, rect, c1, mid, mid, c3);

    let sx = rect.width() / 1280.0;
    let sy = rect.height() / 720.0;
    let origin = rect.min;

    // Halo lumineux (910, 310) rayon 560 dans l'espace 1280×720.
    accent_halo(
        painter,
        origin + Vec2::new(910.0 * sx, 310.0 * sy),
        560.0 * sx.max(sy),
        style.accent,
    );

    // Rubans sinusoïdaux.
    for w in 0..4 {
        let color = if w % 2 == 0 {
            Color32::from_rgba_unmultiplied(255, 255, 255, 41)
        } else {
            hex_alpha(style.accent, 85)
        };
        let mut points = Vec::with_capacity(70);
        let mut x = 0.0;
        while x <= 1280.0 {
            let y = 390.0
                + (x * 0.0036 + style.seed + w as f32 * 0.9 + phase).sin()
                    * (68.0 + w as f32 * 22.0);
            points.push(origin + Vec2::new(x * sx, y * sy));
            x += 16.0;
        }
        painter.add(egui::Shape::line(
            points,
            Stroke::new((2.5 + w as f32) * sy.max(0.7), color),
        ));
    }

    // Triangles translucides à droite.
    let white = Color32::from_rgba_unmultiplied(255, 255, 255, 41);
    for r in 0..4 {
        let r = r as f32;
        let pts = vec![
            origin + Vec2::new((680.0 + r * 120.0) * sx, 720.0 * sy),
            origin
                + Vec2::new(
                    (840.0 + r * 135.0) * sx,
                    (110.0 + (r as i32 % 2) as f32 * 80.0) * sy,
                ),
            origin + Vec2::new((910.0 + r * 135.0) * sx, 720.0 * sy),
        ];
        painter.add(egui::Shape::convex_polygon(pts, white, Stroke::NONE));
    }
}

/// Fond de repli statique : art + assombrissement éventuel + voile de vignettage + teinte
/// dynamique. Aucune vague ni animation : l'arrière-plan reste figé.
pub fn paint_backdrop(
    painter: &egui::Painter,
    rect: Rect,
    style: ArtStyle,
    _phase: f32,
    dim: bool,
) {
    let c1 = theme::color(style.c1);
    let c2 = theme::color(style.c2);
    let c3 = theme::color(style.c3);
    let mid = theme::mix(c1, c2, 0.91);
    gradient_quad(painter, rect, c1, mid, mid, c3);
    let sx = rect.width() / 1280.0;
    let sy = rect.height() / 720.0;
    let origin = rect.min;
    accent_halo(
        painter,
        origin + Vec2::new(910.0 * sx, 310.0 * sy),
        560.0 * sx.max(sy),
        style.accent,
    );

    if dim {
        // Équivalent de `filter: blur(16px) brightness(0.54)` : voile sombre.
        painter.rect_filled(
            rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(4, 6, 11, 132),
        );
    }

    // Halo teinté en bas à gauche (22 % / 84 %).
    radial_fan(
        painter,
        rect.left_top() + Vec2::new(rect.width() * 0.22, rect.height() * 0.84),
        rect.width() * 0.44,
        hex_alpha(style.accent, 52),
        hex_alpha(style.accent, 0),
    );

    // Vignettage vertical (noir bleuté) en trois paliers.
    let black =
        |alpha: f32| Color32::from_rgba_unmultiplied(4, 6, 12, (alpha * 255.0).round() as u8);
    let h = rect.height();
    gradient_vertical(
        painter,
        Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.top() + h * 0.24)),
        black(0.56),
        black(0.04),
    );
    gradient_vertical(
        painter,
        Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + h * 0.24),
            Pos2::new(rect.max.x, rect.top() + h * 0.58),
        ),
        black(0.04),
        black(0.06),
    );
    gradient_vertical(
        painter,
        Rect::from_min_max(Pos2::new(rect.left(), rect.top() + h * 0.58), rect.max),
        black(0.06),
        black(0.84),
    );
}

/// Projette un point dans une forme de rectangle arrondi (pour un maillage borné).
fn project_rounded(pos: Pos2, rect: Rect, radius: f32) -> Pos2 {
    let center = rect.center();
    let half = rect.size() * 0.5;
    let radius = radius.min(half.x).min(half.y);
    let v = pos - center;
    let inner_x = (half.x - radius).max(0.0);
    let inner_y = (half.y - radius).max(0.0);
    let cx = v.x.clamp(-inner_x, inner_x);
    let cy = v.y.clamp(-inner_y, inner_y);
    let dx = v.x - cx;
    let dy = v.y - cy;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist <= radius || dist < 1e-4 {
        pos
    } else {
        let factor = radius / dist;
        center + Vec2::new(cx + dx * factor, cy + dy * factor)
    }
}

/// Remplit un rectangle arrondi avec un dégradé calculé par échantillonnage.
/// Les sommets hors forme sont projetés sur le contour : le rendu reste lisse et arrondi.
pub fn rounded_gradient(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    resolution: usize,
    color_at: impl Fn(Pos2) -> Color32,
) {
    let n = resolution.max(1);
    let mut mesh = Mesh::default();
    for iy in 0..=n {
        for ix in 0..=n {
            let fx = ix as f32 / n as f32;
            let fy = iy as f32 / n as f32;
            let raw = Pos2::new(
                rect.left() + fx * rect.width(),
                rect.top() + fy * rect.height(),
            );
            let pos = project_rounded(raw, rect, radius);
            mesh.colored_vertex(pos, color_at(pos));
        }
    }
    let stride = n as u32 + 1;
    for iy in 0..n as u32 {
        for ix in 0..n as u32 {
            let a = iy * stride + ix;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(c, b, d);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Jaquette du concept (carrée, coins arrondis) : dégradé, orbe, sinusoïde, mono et tag.
///
/// `footer` ajoute le voile sombre bas des cartes de bibliothèque.
pub fn paint_cover_rounded(
    painter: &egui::Painter,
    rect: Rect,
    style: ArtStyle,
    mono: &str,
    tag: Option<&str>,
    radius: f32,
    footer: bool,
) {
    let c1 = theme::color(style.c1);
    let c2 = theme::color(style.c2);
    let accent = theme::color(style.accent);
    let min_side = rect.width().min(rect.height());

    let color_at = |pos: Pos2| -> Color32 {
        let fx = (pos.x - rect.left()) / rect.width();
        let fy = (pos.y - rect.top()) / rect.height();
        // Dégradé linéaire c2 → c1 le long de la diagonale.
        let t = ((fx + fy) * 0.5).clamp(0.0, 1.0);
        let mut color = theme::mix(c2, c1, t);

        // Orbe (256, 210) rayon 290 dans l'espace 512×512.
        let ox = (pos.x - rect.left()) / min_side * 512.0 - 256.0;
        let oy = (pos.y - rect.top()) / min_side * 512.0 - 210.0;
        let dist = (ox * ox + oy * oy).sqrt() / 290.0;
        if dist < 1.0 {
            let alpha = if dist <= 0.55 {
                0.93 + (0.22 - 0.93) * (dist / 0.55)
            } else {
                0.22 * (1.0 - (dist - 0.55) / 0.45)
            };
            color = theme::over(color, accent, alpha);
        }

        if footer {
            let footer_height = (rect.height() * 0.36).max(44.0);
            let from_bottom = rect.bottom() - pos.y;
            if from_bottom < footer_height {
                let alpha = (1.0 - from_bottom / footer_height) * 0.90;
                color = theme::over(color, Color32::BLACK, alpha);
            }
        }
        color
    };

    let resolution = if radius > 0.0 { 12 } else { 1 };
    rounded_gradient(painter, rect, radius, resolution, color_at);

    let clip = painter.with_clip_rect(rect.shrink(0.5));

    // Sinusoïde blanche (y ≈ 340 dans l'espace 512).
    let mut wave = Vec::with_capacity(33);
    for i in 0..=32 {
        let fx = i as f32 / 32.0;
        let x = rect.left() + fx * rect.width();
        let y = rect.top()
            + rect.height() * (340.0 / 512.0)
            + (fx * 512.0 * 0.012 + style.seed).sin() * rect.height() * (28.0 / 512.0);
        wave.push(Pos2::new(x, y));
    }
    clip.add(egui::Shape::line(
        wave,
        Stroke::new(
            (min_side * 3.0 / 512.0).max(0.8),
            Color32::from_rgba_unmultiplied(255, 255, 255, 71),
        ),
    ));

    // Monogramme et tag.
    let mono_size = (min_side * 58.0 / 512.0).max(8.0);
    clip.text(
        Pos2::new(
            rect.center().x,
            rect.top() + rect.height() * (240.0 / 512.0),
        ),
        egui::Align2::CENTER_CENTER,
        mono,
        egui::FontId::proportional(mono_size),
        Color32::WHITE,
    );
    if let Some(tag) = tag {
        let tag_size = (min_side * 17.0 / 512.0).max(4.5);
        if tag_size >= 6.0 {
            clip.text(
                Pos2::new(
                    rect.center().x,
                    rect.top() + rect.height() * (310.0 / 512.0),
                ),
                egui::Align2::CENTER_CENTER,
                tag.to_uppercase(),
                egui::FontId::proportional(tag_size),
                Color32::from_rgba_unmultiplied(255, 255, 255, 189),
            );
        }
    }
}

/// Ancienne jaquette simplifiée, conservée pour l'écran d'accueil historique (`screen.rs`).
pub fn paint_cover(ui: &egui::Ui, rect: Rect, style: ArtStyle, active: bool, label: &str) {
    let painter = ui.painter();
    let radius = if active {
        theme::TILE_RADIUS_ACTIVE
    } else {
        theme::TILE_RADIUS_SMALL
    };
    let rounding = CornerRadius::same(radius);
    painter.rect_filled(rect, rounding, theme::color(style.c2));
    let inset = rect.shrink(12.0);
    painter.rect_filled(
        inset,
        CornerRadius::same(radius.saturating_sub(6).max(4)),
        theme::color(style.c1),
    );

    let band = Rect::from_min_max(
        egui::pos2(rect.min.x + 10.0, rect.max.y - 26.0),
        egui::pos2(rect.max.x - 10.0, rect.max.y - 18.0),
    );
    painter.rect_filled(band, CornerRadius::same(4), theme::color(style.accent));

    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(if active { 34.0 } else { 22.0 }),
        Color32::WHITE,
    );

    if active {
        painter.rect_stroke(
            rect,
            rounding,
            egui::Stroke::new(3.0, theme::ps_blue()),
            StrokeKind::Inside,
        );
    }
}
