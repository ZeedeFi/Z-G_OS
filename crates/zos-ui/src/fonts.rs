//! Typographie de Z-G OS : Source Sans 3 (Adobe, licence SIL OFL 1.1), intégrée au binaire.
//!
//! Quatre graisses statiques. `Regular` remplace la police proportionnelle par défaut d'egui :
//! tout le texte existant (`FontId::proportional`) bascule donc sans autre changement. Les
//! trois autres graisses sont exposées par des familles nommées (voir `theme::font_*`).
//! Les polices d'egui restent en repli pour les symboles absents de Source Sans.

use std::sync::Arc;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};

const LIGHT: &[u8] = include_bytes!("../assets/fonts/SourceSans3-Light.ttf");
const REGULAR: &[u8] = include_bytes!("../assets/fonts/SourceSans3-Regular.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/SourceSans3-Semibold.ttf");
const BOLD: &[u8] = include_bytes!("../assets/fonts/SourceSans3-Bold.ttf");

pub const FAMILY_LIGHT: &str = "zos-light";
pub const FAMILY_SEMIBOLD: &str = "zos-semibold";
pub const FAMILY_BOLD: &str = "zos-bold";

const FACE_LIGHT: &str = "SourceSans3-Light";
const FACE_REGULAR: &str = "SourceSans3-Regular";
const FACE_SEMIBOLD: &str = "SourceSans3-Semibold";
const FACE_BOLD: &str = "SourceSans3-Bold";

/// Installe les polices. À appeler une seule fois, à la création du contexte egui.
pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    let faces: [(&str, &'static [u8]); 4] = [
        (FACE_LIGHT, LIGHT),
        (FACE_REGULAR, REGULAR),
        (FACE_SEMIBOLD, SEMIBOLD),
        (FACE_BOLD, BOLD),
    ];
    for (name, bytes) in faces {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }

    // Polices d'egui d'origine, conservées en repli derrière chaque graisse.
    let fallback: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, FACE_REGULAR.to_owned());

    let weighted = [
        (FAMILY_LIGHT, FACE_LIGHT),
        (FAMILY_SEMIBOLD, FACE_SEMIBOLD),
        (FAMILY_BOLD, FACE_BOLD),
    ];
    for (family, face) in weighted {
        let mut stack = vec![face.to_owned()];
        stack.extend(fallback.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(family.into()), stack);
    }

    ctx.set_fonts(fonts);
}
