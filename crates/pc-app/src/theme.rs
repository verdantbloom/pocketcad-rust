use egui::epaint::text::{FontData, FontDefinitions};
use egui::{Color32, FontFamily, FontId, TextStyle, Theme};

/// One font, Hack, because its licence is permissive.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    fonts.font_data.insert("Hack".into(), FontData::from_static(epaint_default_fonts::HACK_REGULAR).into());
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec!["Hack".into()]);
    }
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|style| {
        for (kind, size) in [
            (TextStyle::Small, 11.0),
            (TextStyle::Body, 12.5),
            (TextStyle::Button, 12.5),
            (TextStyle::Monospace, 12.5),
            (TextStyle::Heading, 14.0),
        ] {
            style.text_styles.insert(kind, FontId::new(size, FontFamily::Proportional));
        }
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    });
}

/// Colours of the 3D view.
pub struct Palette {
    pub background: Color32,
    pub solid: Color32,
    pub edge: Color32,
    pub grid: Color32,
    pub axis_x: Color32,
    pub axis_y: Color32,
    pub axis_z: Color32,
}

pub fn palette(theme: Theme) -> Palette {
    let c = Color32::from_rgb;
    let (background, solid, edge, grid) = match theme {
        Theme::Dark => (c(24, 27, 32), c(126, 158, 196), c(8, 10, 14), c(52, 57, 66)),
        Theme::Light => (c(238, 241, 245), c(142, 174, 212), c(28, 36, 48), c(205, 211, 220)),
    };
    let (axis_x, axis_y, axis_z) = (c(214, 74, 74), c(82, 165, 82), c(76, 126, 224));
    Palette { background, solid, edge, grid, axis_x, axis_y, axis_z }
}

pub fn error(visuals: &egui::Visuals) -> Color32 {
    if visuals.dark_mode { Color32::from_rgb(255, 128, 118) } else { Color32::from_rgb(176, 28, 20) }
}
