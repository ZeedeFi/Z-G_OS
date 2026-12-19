//! Tokens graphiques extraits du concept HTML de référence.
//!
//! Souligne : ce fichier est un squelette. Les valeurs proviennent des variables CSS du concept
//! `co'cept beta final et magnifique fais par gemini.html` et seront affinées quand le concept
//! définitif sera fourni.

use eframe::egui::{Color32, FontFamily, FontId};

/// Convertit `#RRGGBB` en couleur egui. Retourne le magenta en cas d'erreur : visible pendant
/// le développement, jamais silencieusement noir.
pub fn color(hex: &str) -> Color32 {
    let raw = hex.strip_prefix('#').unwrap_or(hex);
    if raw.len() != 6 {
        return Color32::from_rgb(255, 0, 255);
    }
    let channel = |from: usize| u8::from_str_radix(&raw[from..from + 2], 16).unwrap_or(255);
    Color32::from_rgb(channel(0), channel(2), channel(4))
}

pub fn bg_base() -> Color32 {
    color("#05070C")
}

pub fn text_primary() -> Color32 {
    color("#F6F8FC")
}

pub fn text_secondary() -> Color32 {
    Color32::from_rgba_unmultiplied(246, 248, 252, 173)
}

pub fn text_muted() -> Color32 {
    Color32::from_rgba_unmultiplied(246, 248, 252, 112)
}

pub fn border_active() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 242)
}

/// Texte sombre posé sur les pastilles blanches.
pub fn dark_text() -> Color32 {
    color("#05070C")
}

/// Mélange linéaire (premultiplié non géré : usage interne sur couleurs opaques).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

/// Applique une opacité (0..=1) à une couleur.
pub fn with_opacity(c: Color32, opacity: f32) -> Color32 {
    let a = (c.a() as f32 * opacity.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Opacité alpha (0..=1) sur une couleur par composition "over" simple.
pub fn over(base: Color32, top: Color32, alpha: f32) -> Color32 {
    let a = alpha.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (base.r() as f32 * (1.0 - a) + top.r() as f32 * a).round() as u8,
        (base.g() as f32 * (1.0 - a) + top.g() as f32 * a).round() as u8,
        (base.b() as f32 * (1.0 - a) + top.b() as f32 * a).round() as u8,
        255,
    )
}

pub fn ps_blue() -> Color32 {
    color("#3B82F6")
}

pub fn ps_cyan() -> Color32 {
    color("#38BDF8")
}

pub fn ps_gold() -> Color32 {
    color("#F5D076")
}

pub fn surface_glass() -> Color32 {
    Color32::from_rgba_unmultiplied(13, 18, 30, 184)
}

pub fn surface_glass_strong() -> Color32 {
    Color32::from_rgba_unmultiplied(9, 13, 22, 235)
}

pub fn border_subtle() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 36)
}

pub fn success() -> Color32 {
    color("#4ADE80")
}

pub fn surface(rgb: (u8, u8, u8)) -> Color32 {
    Color32::from_rgba_unmultiplied(rgb.0, rgb.1, rgb.2, 184)
}

/// Graisses Source Sans 3 (voir `fonts::install`). `FontId::proportional` reste en Regular.
pub fn font_light(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(crate::fonts::FAMILY_LIGHT.into()))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(crate::fonts::FAMILY_SEMIBOLD.into()))
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(crate::fonts::FAMILY_BOLD.into()))
}

/// Encre des voiles et vignettes (même teinte que `bg_base`, avec transparence au choix).
pub fn ink(alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(3, 5, 10, alpha)
}

/// Liseré fin des surfaces de verre (bord intérieur).
pub fn hairline() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 40)
}

/// Reflet supérieur des surfaces de verre (arête éclairée).
pub fn hairline_lit() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 72)
}

/// Verre des panneaux flottants (centre de contrôle, toasts).
pub fn glass_panel() -> Color32 {
    Color32::from_rgba_unmultiplied(14, 18, 28, 244)
}

/// Rayons, espacements et proportions du concept.
pub const TILE_ACTIVE_PX: f32 = 320.0;
pub const TILE_SMALL_PX: f32 = 180.0;
pub const TILE_RADIUS_ACTIVE: u8 = 26;
pub const TILE_RADIUS_SMALL: u8 = 18;
pub const TILE_GAP: f32 = 18.0;
pub const EDGE_X: f32 = 48.0;
pub const EDGE_BOTTOM: f32 = 32.0;

/// Durées d'animation (secondes) vérifiées dans le CSS du concept premium.
pub const EASE_LEAP: f32 = 0.68;
pub const EASE_PS5: f32 = 0.55;
pub const VEIL_DURATION: f32 = 0.68;
pub const NAV_UNDERLINE: f32 = 0.35;
pub const BOOT_FADE: f32 = 0.58;
pub const ROW_SWEEP: f32 = 2.6;
pub const TILE_IDLE: f32 = 7.0;
pub const AURORA_DRIFT: f32 = 26.0;
pub const KEN_BURNS: f32 = 24.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn couleurs_du_concept() {
        assert_eq!(bg_base(), Color32::from_rgb(5, 7, 12));
        assert_eq!(ps_blue(), Color32::from_rgb(59, 130, 246));
    }
}
