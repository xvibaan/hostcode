use std::sync::Arc;

use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, CornerRadius, Spacing, Stroke,
    TextStyle, Vec2, Visuals,
};

use crate::platform;

pub const BG_CANVAS: Color32 = Color32::from_rgb(13, 16, 21);
pub const BG_PANEL: Color32 = Color32::from_rgb(18, 22, 30);
pub const BG_SURFACE: Color32 = Color32::from_rgb(27, 34, 45);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(38, 47, 61);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(230, 237, 243);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);
pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(96, 165, 250);
pub const BG_HOVER: Color32 = Color32::from_rgb(34, 43, 57);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(35, 45, 62);
pub const SUCCESS: Color32 = Color32::from_rgb(74, 222, 128);
pub const WARNING: Color32 = Color32::from_rgb(250, 204, 21);
pub const ACCENT_SECONDARY: Color32 = Color32::from_rgb(56, 189, 248);

/// Load the OS native UI font (Segoe UI / SF / DejaVu-Noto) when present
/// so text looks like a native app on each platform.
fn apply_system_font(ctx: &egui::Context) {
    for path in platform::system_font_paths() {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = FontDefinitions::default();
            fonts
                .font_data
                .insert("hostcode-system".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "hostcode-system".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
}

pub fn apply(ctx: &egui::Context) {
    apply_system_font(ctx);
    // Follow the OS light/dark setting for egui's own widgets; the editor
    // canvas itself stays dark like other code editors.
    ctx.set_theme(egui::ThemePreference::System);
    let (ar, ag, ab) = platform::accent_rgb();
    let accent = Color32::from_rgb(ar, ag, ab);
    let radius = CornerRadius::same(platform::corner_radius() as u8);
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_SURFACE;
    visuals.extreme_bg_color = BG_CANVAS;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.selection.bg_fill = accent.gamma_multiply(0.32);
    visuals.selection.stroke = Stroke::new(1.0_f32, accent);

    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.corner_radius = radius;

    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.corner_radius = radius;

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.hovered.corner_radius = radius;

    visuals.widgets.active.bg_fill = Color32::from_rgb(45, 58, 78);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_SECONDARY);
    visuals.widgets.active.corner_radius = radius;

    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing = Spacing {
            item_spacing: Vec2::new(8.0, 6.0),
            button_padding: Vec2::new(10.0, 5.0),
            menu_margin: Margin::same(8),
            indent: 16.0,
            interact_size: Vec2::new(42.0, 24.0),
            ..style.spacing
        };
        style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(11.5));
        style.text_styles.insert(TextStyle::Heading, FontId::proportional(18.0));
        style.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0));
    });
}
