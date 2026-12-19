use std::sync::Arc;

use egui::{Color32, FontData, FontDefinitions, FontFamily, Rounding, Stroke, Visuals};

use crate::platform;

pub const BG_CANVAS: Color32 = Color32::from_rgb(14, 17, 22);
pub const BG_PANEL: Color32 = Color32::from_rgb(21, 26, 34);
pub const BG_SURFACE: Color32 = Color32::from_rgb(30, 37, 48);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(42, 51, 66);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(230, 237, 243);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(139, 148, 158);
pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(79, 140, 255);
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
    let radius = Rounding::same(platform::corner_radius());
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_SURFACE;
    visuals.extreme_bg_color = BG_CANVAS;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.selection.bg_fill = accent.gamma_multiply(0.32);
    visuals.selection.stroke = Stroke::new(1.0_f32, accent);

    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.rounding = radius;

    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.rounding = radius;

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(39, 48, 62);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.hovered.rounding = radius;

    visuals.widgets.active.bg_fill = Color32::from_rgb(45, 58, 78);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_SECONDARY);
    visuals.widgets.active.rounding = radius;

    ctx.set_visuals(visuals);
}
