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
        space(style, false);
    });
}

/// The least width and height of what a finger has to hit.
pub const FINGER: f32 = 40.0;

fn space(style: &mut egui::Style, touch: bool) {
    let spacing = &mut style.spacing;
    if touch {
        spacing.button_padding = egui::vec2(10.0, 4.0);
        spacing.item_spacing = egui::vec2(6.0, 4.0);
        spacing.interact_size = egui::vec2(FINGER, FINGER);
        spacing.icon_width = 20.0;
        spacing.icon_width_inner = 12.0;
    } else {
        let usual = egui::style::Spacing::default();
        spacing.button_padding = egui::vec2(8.0, 4.0);
        spacing.item_spacing = egui::vec2(8.0, 6.0);
        spacing.interact_size = usual.interact_size;
        spacing.icon_width = usual.icon_width;
        spacing.icon_width_inner = usual.icon_width_inner;
    }
    // Rows that scroll sideways follow an ordinary mouse wheel.
    style.always_scroll_the_only_direction = touch;
}

/// Makes everything large enough for fingers, or as it was.
pub fn set_touch(ui: &mut egui::Ui, on: bool) {
    if is_touch(ui) != on {
        ui.ctx().all_styles_mut(|style| space(style, on));
        let style = ui.ctx().global_style();
        ui.set_style(style);
    }
}

/// Makes everything in this part of the window large enough for fingers.
pub fn touch_here(ui: &mut egui::Ui) {
    space(ui.style_mut(), true);
}

pub fn is_touch(ui: &egui::Ui) -> bool {
    ui.spacing().interact_size.y >= FINGER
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
    pub sketch: SketchPalette,
}

pub struct SketchPalette {
    /// What can still move.
    pub free: Color32,
    /// What cannot.
    pub settled: Color32,
    pub construction: Color32,
    pub selected: Color32,
    /// Sizes and the marks of other constraints.
    pub mark: Color32,
}

pub fn palette(theme: Theme) -> Palette {
    let c = Color32::from_rgb;
    let (background, solid, edge, grid) = match theme {
        Theme::Dark => (c(24, 27, 32), c(126, 158, 196), c(8, 10, 14), c(52, 57, 66)),
        Theme::Light => (c(238, 241, 245), c(142, 174, 212), c(28, 36, 48), c(205, 211, 220)),
    };
    let (axis_x, axis_y, axis_z) = (c(214, 74, 74), c(82, 165, 82), c(76, 126, 224));
    let (free, settled, construction, selected, mark) = match theme {
        Theme::Dark => {
            (c(120, 180, 255), c(120, 220, 140), c(170, 160, 190), c(255, 190, 60), c(205, 210, 220))
        }
        Theme::Light => (c(20, 90, 200), c(10, 120, 50), c(120, 105, 145), c(200, 90, 0), c(60, 66, 78)),
    };
    let sketch = SketchPalette { free, settled, construction, selected, mark };
    Palette { background, solid, edge, grid, axis_x, axis_y, axis_z, sketch }
}

pub fn error(visuals: &egui::Visuals) -> Color32 {
    if visuals.dark_mode { Color32::from_rgb(255, 128, 118) } else { Color32::from_rgb(176, 28, 20) }
}
