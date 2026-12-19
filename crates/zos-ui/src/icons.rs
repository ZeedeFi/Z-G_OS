//! Symboles PS et pictogrammes vectoriels du concept, dessinés sans police externe.
//!
//! Les glyphes ✕ ○ □ △ sont tracés à la main : les polices par défaut d'egui ne les
//! contiennent pas, ce qui produisait des carrés « tofu » à l'écran.

use std::f32::consts::{PI, TAU};

use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};

pub const CROSS: &str = "✕";
pub const SQUARE: &str = "□";
pub const TRIANGLE: &str = "△";
pub const CIRCLE: &str = "○";
pub const DPAD: &str = "D-pad";

pub fn hint(symbol: &str, label: &str) -> String {
    format!("{symbol}  {label}")
}

/// Glyphes de la croix directionnelle PS.
#[derive(Debug, Clone, Copy)]
pub enum PsGlyph {
    Cross,
    Circle,
    Square,
    Triangle,
}

pub fn paint_ps_glyph(painter: &Painter, center: Pos2, size: f32, glyph: PsGlyph, color: Color32) {
    let h = size * 0.26;
    let stroke = Stroke::new((size * 0.095).max(1.1), color);
    match glyph {
        PsGlyph::Cross => {
            painter.line_segment(
                [center + Vec2::new(-h, -h), center + Vec2::new(h, h)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(h, -h), center + Vec2::new(-h, h)],
                stroke,
            );
        }
        PsGlyph::Circle => {
            painter.circle_stroke(center, h * 0.92, stroke);
        }
        PsGlyph::Square => {
            let rect = Rect::from_center_size(center, Vec2::splat(h * 1.72));
            painter.rect_stroke(rect, CornerRadius::same(1), stroke, StrokeKind::Middle);
        }
        PsGlyph::Triangle => {
            let points = vec![
                center + Vec2::new(0.0, -h * 1.05),
                center + Vec2::new(h * 1.05, h * 0.82),
                center + Vec2::new(-h * 1.05, h * 0.82),
            ];
            painter.add(egui::Shape::closed_line(points, stroke));
        }
    }
}

/// Pastille ronde `ps-sym` (20 px) contenant un glyphe PS.
pub fn paint_ps_chip(
    painter: &Painter,
    center: Pos2,
    diameter: f32,
    glyph: PsGlyph,
    glow: Option<f32>,
) {
    if let Some(intensity) = glow {
        painter.circle_filled(
            center,
            diameter * 0.5 + 3.0,
            Color32::from_rgba_unmultiplied(125, 195, 255, (intensity * 90.0) as u8),
        );
    }
    painter.circle_filled(
        center,
        diameter * 0.5,
        Color32::from_rgba_unmultiplied(255, 255, 255, 36),
    );
    painter.circle_stroke(
        center,
        diameter * 0.5 - 0.5,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 77)),
    );
    paint_ps_glyph(painter, center, diameter, glyph, Color32::WHITE);
}

/// Petit pictogramme de section des réglages (trait fin blanc).
pub fn paint_section_icon(painter: &Painter, rect: Rect, index: usize) {
    paint_section_icon_colored(
        painter,
        rect,
        index,
        Color32::from_rgba_unmultiplied(255, 255, 255, 232),
    );
}

/// Variante colorée du pictogramme de section (ligne focalisée sur pastille blanche).
pub fn paint_section_icon_colored(painter: &Painter, rect: Rect, index: usize, color: Color32) {
    let c = rect.center();
    let r = rect.width() * 0.5;
    let stroke = Stroke::new(1.7, color);
    match index % 6 {
        0 => {
            // Livret utilisateur
            let left = Rect::from_center_size(
                c + Vec2::new(-r * 0.45, 0.0),
                Vec2::new(r * 0.78, r * 1.35),
            );
            let right =
                Rect::from_center_size(c + Vec2::new(r * 0.45, 0.0), Vec2::new(r * 0.78, r * 1.35));
            painter.rect_stroke(left, CornerRadius::same(1), stroke, StrokeKind::Middle);
            painter.rect_stroke(right, CornerRadius::same(1), stroke, StrokeKind::Middle);
        }
        1 => {
            // Accessibilité : tête et buste
            painter.circle_stroke(c + Vec2::new(0.0, -r * 0.62), r * 0.26, stroke);
            painter.add(egui::Shape::line(
                vec![
                    c + Vec2::new(-r * 0.72, -r * 0.12),
                    c + Vec2::new(0.0, -r * 0.32),
                    c + Vec2::new(r * 0.72, -r * 0.12),
                ],
                stroke,
            ));
            painter.line_segment(
                [c + Vec2::new(0.0, -r * 0.28), c + Vec2::new(0.0, r * 0.78)],
                stroke,
            );
            painter.line_segment(
                [
                    c + Vec2::new(-r * 0.42, r * 0.78),
                    c + Vec2::new(r * 0.42, r * 0.78),
                ],
                stroke,
            );
        }
        2 => {
            // Réseau / globe
            painter.circle_stroke(c, r * 0.88, stroke);
            painter.line_segment(
                [c + Vec2::new(-r * 0.88, 0.0), c + Vec2::new(r * 0.88, 0.0)],
                stroke,
            );
            let mut pts = Vec::new();
            for i in 0..=16 {
                let a = i as f32 / 16.0 * TAU;
                pts.push(c + Vec2::new(a.cos() * r * 0.42, a.sin() * r * 0.88));
            }
            painter.add(egui::Shape::line(pts, Stroke::new(1.4, stroke.color)));
        }
        3 => {
            // Utilisateurs
            painter.circle_stroke(c + Vec2::new(-r * 0.32, -r * 0.42), r * 0.28, stroke);
            painter.circle_stroke(c + Vec2::new(r * 0.42, -r * 0.26), r * 0.24, stroke);
            let mut body = Vec::new();
            for i in 0..=12 {
                let a = std::f32::consts::PI + i as f32 / 12.0 * std::f32::consts::PI;
                body.push(
                    c + Vec2::new(
                        -r * 0.32 + a.cos() * r * 0.62,
                        r * 0.78 + a.sin() * r * 0.52,
                    ),
                );
            }
            painter.add(egui::Shape::line(body, stroke));
        }
        4 => {
            // Famille / foyer
            painter.add(egui::Shape::closed_line(
                vec![
                    c + Vec2::new(-r * 0.86, -r * 0.05),
                    c + Vec2::new(0.0, -r * 0.84),
                    c + Vec2::new(r * 0.86, -r * 0.05),
                ],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![
                    c + Vec2::new(-r * 0.62, r * 0.05),
                    c + Vec2::new(-r * 0.62, r * 0.78),
                    c + Vec2::new(r * 0.62, r * 0.78),
                    c + Vec2::new(r * 0.62, r * 0.05),
                ],
                stroke,
            ));
        }
        _ => {
            // Système : roue dentée simplifiée
            painter.circle_stroke(c, r * 0.36, stroke);
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                let dir = Vec2::new(a.cos(), a.sin());
                painter.line_segment([c + dir * r * 0.52, c + dir * r * 0.92], stroke);
            }
        }
    }
}

/// Coche ou flèche des badges de jaquette.
pub fn paint_badge_glyph(painter: &Painter, center: Pos2, kind_badge: bool, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    if kind_badge {
        painter.add(egui::Shape::line(
            vec![
                center + Vec2::new(-4.2, 0.4),
                center + Vec2::new(-1.0, 3.6),
                center + Vec2::new(4.4, -3.2),
            ],
            stroke,
        ));
    } else {
        painter.line_segment(
            [center + Vec2::new(0.0, -4.6), center + Vec2::new(0.0, 4.2)],
            stroke,
        );
        painter.add(egui::Shape::line(
            vec![
                center + Vec2::new(-3.4, 1.0),
                center + Vec2::new(0.0, 4.4),
                center + Vec2::new(3.4, 1.0),
            ],
            stroke,
        ));
    }
}

/// Pictogrammes minimalistes du centre de contrôle (tracés vectoriels, 24 px de référence).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlGlyph {
    Home,
    Downloads,
    Account,
    Sound { muted: bool },
    Power,
    Standby,
    SwitchUser,
}

/// Trace un pictogramme du centre de contrôle centré sur `center`, dans un carré `size`.
pub fn paint_control_icon(
    painter: &Painter,
    center: Pos2,
    size: f32,
    glyph: ControlGlyph,
    color: Color32,
) {
    let k = size / 24.0;
    let s = Stroke::new((1.85 * k).max(1.2), color);
    let p = |x: f32, y: f32| center + Vec2::new(x * k, y * k);
    let line = |points: Vec<Pos2>| {
        painter.add(egui::Shape::line(points, s));
    };
    let arc = |cx: f32, cy: f32, r: f32, from: f32, to: f32, steps: usize| -> Vec<Pos2> {
        (0..=steps)
            .map(|i| {
                let a = from + (to - from) * i as f32 / steps as f32;
                p(cx + a.cos() * r, cy + a.sin() * r)
            })
            .collect()
    };
    match glyph {
        ControlGlyph::Home => {
            // Toit + façade + porte.
            line(vec![p(-8.4, -0.8), p(0.0, -8.2), p(8.4, -0.8)]);
            line(vec![
                p(-6.2, 0.6),
                p(-6.2, 7.6),
                p(-2.2, 7.6),
                p(-2.2, 2.8),
                p(2.2, 2.8),
                p(2.2, 7.6),
                p(6.2, 7.6),
                p(6.2, 0.6),
            ]);
        }
        ControlGlyph::Downloads => {
            // Flèche descendante dans un bac.
            painter.line_segment([p(0.0, -8.2), p(0.0, 2.4)], s);
            line(vec![p(-3.6, -1.4), p(0.0, 2.4), p(3.6, -1.4)]);
            line(vec![p(-7.2, 4.2), p(-7.2, 7.8), p(7.2, 7.8), p(7.2, 4.2)]);
        }
        ControlGlyph::Account => {
            // Tête + buste.
            painter.circle_stroke(p(0.0, -3.6), 3.1 * k, s);
            line(arc(0.0, 7.8, 6.2, PI, TAU, 20));
        }
        ControlGlyph::Sound { muted } => {
            line(vec![
                p(-7.4, -2.4),
                p(-3.4, -2.4),
                p(1.0, -6.6),
                p(1.0, 6.6),
                p(-3.4, 2.4),
                p(-7.4, 2.4),
                p(-7.4, -2.4),
            ]);
            if muted {
                painter.line_segment([p(-8.0, -8.0), p(8.4, 8.4)], s);
            } else {
                line(arc(1.6, 0.0, 4.0, -0.78, 0.78, 10));
                line(arc(1.6, 0.0, 6.8, -0.72, 0.72, 12));
            }
        }
        ControlGlyph::Power | ControlGlyph::Standby => {
            // Symbole d'alimentation standard (arc ouvert en haut + trait vertical).
            let gap = 0.62;
            line(arc(0.0, 0.9, 7.2, -PI * 0.5 + gap, 1.5 * PI - gap, 26));
            painter.line_segment([p(0.0, -8.4), p(0.0, -0.6)], s);
        }
        ControlGlyph::SwitchUser => {
            // Deux flèches croisées (changer de compte).
            painter.line_segment([p(-7.6, -3.2), p(7.0, -3.2)], s);
            line(vec![p(3.6, -6.6), p(7.0, -3.2), p(3.6, 0.2)]);
            painter.line_segment([p(7.6, 3.2), p(-7.0, 3.2)], s);
            line(vec![p(-3.6, 0.2), p(-7.0, 3.2), p(-3.6, 6.6)]);
        }
    }
}

/// Pictogrammes vectoriels des menus d'options façon PS5 (24 px de référence).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionGlyph {
    Play,
    Close,
    Updates,
    Content,
    Delete,
    Info,
    Copyright,
    Version,
    Grid,
    Sort,
}

/// Trace un pictogramme de menu d'options centré sur `center`, dans un carré `size`.
pub fn paint_option_icon(
    painter: &Painter,
    center: Pos2,
    size: f32,
    glyph: OptionGlyph,
    color: Color32,
) {
    let k = size / 24.0;
    let s = Stroke::new((1.8 * k).max(1.2), color);
    let p = |x: f32, y: f32| center + Vec2::new(x * k, y * k);
    let line = |points: Vec<Pos2>| {
        painter.add(egui::Shape::line(points, s));
    };
    match glyph {
        OptionGlyph::Play => {
            painter.add(egui::Shape::convex_polygon(
                vec![p(-4.8, -6.8), p(6.8, 0.0), p(-4.8, 6.8)],
                color,
                Stroke::NONE,
            ));
        }
        OptionGlyph::Close => {
            painter.circle_stroke(center, 7.4 * k, s);
            painter.line_segment([p(-3.1, -3.1), p(3.1, 3.1)], s);
            painter.line_segment([p(3.1, -3.1), p(-3.1, 3.1)], s);
        }
        OptionGlyph::Updates => {
            // Mise à jour : cercle et flèche montante.
            painter.circle_stroke(center, 7.4 * k, s);
            painter.line_segment([p(0.0, 4.0), p(0.0, -3.6)], s);
            line(vec![p(-3.0, -0.7), p(0.0, -3.7), p(3.0, -0.7)]);
        }
        OptionGlyph::Content => {
            // Boîte / contenu du jeu.
            let lid = Rect::from_min_max(p(-7.0, -2.6), p(7.0, 6.8));
            painter.rect_stroke(
                lid,
                CornerRadius::same((2.0 * k).round() as u8),
                s,
                StrokeKind::Inside,
            );
            line(vec![
                p(-7.0, -2.6),
                p(-7.0, -4.6),
                p(-2.5, -4.6),
                p(-2.5, -2.6),
            ]);
            line(vec![p(7.0, -2.6), p(7.0, -4.6), p(2.5, -4.6), p(2.5, -2.6)]);
            painter.line_segment([p(0.0, -2.6), p(0.0, 0.4)], s);
        }
        OptionGlyph::Delete => {
            // Corbeille.
            line(vec![p(-7.2, -4.6), p(7.2, -4.6)]);
            line(vec![
                p(-2.6, -4.6),
                p(-2.6, -6.8),
                p(2.6, -6.8),
                p(2.6, -4.6),
            ]);
            line(vec![p(-5.3, -4.6), p(-4.4, 7.0), p(4.4, 7.0), p(5.3, -4.6)]);
            painter.line_segment([p(-1.7, -1.6), p(-1.5, 4.0)], s);
            painter.line_segment([p(1.7, -1.6), p(1.5, 4.0)], s);
        }
        OptionGlyph::Info => {
            painter.circle_stroke(center, 7.5 * k, s);
            painter.circle_filled(p(0.0, -3.5), 1.25 * k, color);
            painter.line_segment([p(0.0, -0.7), p(0.0, 4.6)], s);
        }
        OptionGlyph::Copyright => {
            painter.circle_stroke(center, 7.5 * k, s);
            painter.text(
                center - Vec2::new(0.0, 0.6 * k),
                egui::Align2::CENTER_CENTER,
                "C",
                egui::FontId::proportional(size * 0.60),
                color,
            );
        }
        OptionGlyph::Version => {
            // Dièse « # » (numéro de version).
            painter.line_segment([p(-2.4, -7.0), p(-3.2, 7.0)], s);
            painter.line_segment([p(3.2, -7.0), p(2.4, 7.0)], s);
            painter.line_segment([p(-6.8, -2.2), p(6.8, -2.2)], s);
            painter.line_segment([p(-6.8, 2.2), p(6.8, 2.2)], s);
        }
        OptionGlyph::Grid => {
            // Grille 2×2 (application Bibliothèque de jeux).
            for (x, y) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
                let cell = Rect::from_center_size(p(x, y), Vec2::splat(5.4 * k));
                painter.rect_stroke(
                    cell,
                    CornerRadius::same((1.2 * k).round() as u8),
                    s,
                    StrokeKind::Middle,
                );
            }
        }
        OptionGlyph::Sort => {
            // Deux flèches alternées (tri).
            painter.line_segment([p(-4.4, 5.2), p(-4.4, -5.6)], s);
            line(vec![p(-7.1, -2.9), p(-4.4, -5.8), p(-1.7, -2.9)]);
            painter.line_segment([p(4.4, -5.2), p(4.4, 5.6)], s);
            line(vec![p(1.7, 2.9), p(4.4, 5.8), p(7.1, 2.9)]);
        }
    }
}

/// Coche des options de réglage (popover).
pub fn paint_check(painter: &Painter, center: Pos2, color: Color32) {
    painter.add(egui::Shape::line(
        vec![
            center + Vec2::new(-4.5, 0.5),
            center + Vec2::new(-1.0, 4.0),
            center + Vec2::new(4.8, -3.6),
        ],
        Stroke::new(2.0, color),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symboles_stables() {
        assert_eq!(CROSS, "✕");
        assert!(hint(CROSS, "Jouer").contains("Jouer"));
    }
}
