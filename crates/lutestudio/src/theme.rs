//! Visual identity: a warm, low-glare dark theme (ebony, spruce and brass).

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};

pub const BG0: Color32 = Color32::from_rgb(0x15, 0x16, 0x1a);
pub const BG1: Color32 = Color32::from_rgb(0x1c, 0x1e, 0x23);
pub const BG2: Color32 = Color32::from_rgb(0x25, 0x28, 0x2e);
pub const BG3: Color32 = Color32::from_rgb(0x30, 0x34, 0x3c);
pub const PAPER: Color32 = Color32::from_rgb(0x1f, 0x21, 0x26);
pub const LINE: Color32 = Color32::from_rgb(0x3a, 0x3e, 0x47);
pub const STAFF: Color32 = Color32::from_rgb(0x5a, 0x5f, 0x6a);
pub const TEXT: Color32 = Color32::from_rgb(0xdc, 0xd6, 0xc8);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x8e, 0x89, 0x7f);
pub const NOTE: Color32 = Color32::from_rgb(0xf2, 0xe8, 0xd5);
pub const ACCENT: Color32 = Color32::from_rgb(0xe3, 0xa4, 0x4b);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(0x8a, 0x64, 0x30);
pub const TEAL: Color32 = Color32::from_rgb(0x5f, 0xb4, 0xae);
pub const RED: Color32 = Color32::from_rgb(0xd4, 0x63, 0x5c);
pub const GREEN: Color32 = Color32::from_rgb(0x84, 0xc0, 0x6a);
pub const PLAYHEAD: Color32 = Color32::from_rgb(0xf0, 0x7a, 0x4a);

// Instrument rendering colours.
pub const EBONY: Color32 = Color32::from_rgb(0x1d, 0x17, 0x14);
pub const ROSEWOOD: Color32 = Color32::from_rgb(0x3a, 0x24, 0x1a);
pub const SPRUCE: Color32 = Color32::from_rgb(0xc9, 0xa8, 0x6e);
pub const FRET: Color32 = Color32::from_rgb(0xb8, 0xb4, 0xa8);
pub const NUT: Color32 = Color32::from_rgb(0xe8, 0xe0, 0xc8);
pub const STRING_NYLON: Color32 = Color32::from_rgb(0xe9, 0xe4, 0xd8);
pub const STRING_GUT: Color32 = Color32::from_rgb(0xd9, 0xc4, 0x8e);
pub const STRING_STEEL: Color32 = Color32::from_rgb(0xc6, 0xcc, 0xd2);
pub const STRING_BRONZE: Color32 = Color32::from_rgb(0xc8, 0x9a, 0x5a);
pub const STRING_SILVER: Color32 = Color32::from_rgb(0xb8, 0xbc, 0xc4);

pub fn track_color(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn apply(ctx: &egui::Context) {
    // Hack carries arrows, geometric shapes and music glyphs that the UI font lacks.
    let mut fonts = egui::FontDefinitions::default();
    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.push("Hack".to_owned());
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG1;
    v.window_fill = BG1;
    v.extreme_bg_color = BG0;
    v.faint_bg_color = BG2;
    v.code_bg_color = BG2;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = CornerRadius::same(6);
    v.menu_corner_radius = CornerRadius::same(5);
    v.selection.bg_fill = ACCENT_DIM;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.override_text_color = Some(TEXT);
    let r = CornerRadius::same(4);
    v.widgets.noninteractive.bg_fill = BG1;
    v.widgets.noninteractive.weak_bg_fill = BG1;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.corner_radius = r;
    v.widgets.inactive.bg_fill = BG2;
    v.widgets.inactive.weak_bg_fill = BG2;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x34, 0x38, 0x40));
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.corner_radius = r;
    v.widgets.hovered.bg_fill = BG3;
    v.widgets.hovered.weak_bg_fill = BG3;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_DIM);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, NOTE);
    v.widgets.hovered.corner_radius = r;
    v.widgets.active.bg_fill = Color32::from_rgb(0x3a, 0x33, 0x2a);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0x3a, 0x33, 0x2a);
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.5, NOTE);
    v.widgets.active.corner_radius = r;
    v.widgets.open = v.widgets.active;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 5.0);
        s.spacing.button_padding = egui::vec2(7.0, 3.0);
        s.spacing.slider_width = 130.0;
        s.spacing.interact_size.y = 22.0;
        s.text_styles.insert(TextStyle::Body, FontId::new(13.5, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(13.5, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(11.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Heading, FontId::new(17.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace));
    });
}

/// Section heading used throughout the side panels.
pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(text.to_uppercase()).size(10.5).color(TEXT_DIM).strong());
    ui.add_space(1.0);
}
