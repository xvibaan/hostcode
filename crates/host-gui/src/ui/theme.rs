use egui::{Color32, Rounding, Stroke, Visuals};

pub const BG_CANVAS: Color32 = Color32::from_rgb(14, 17, 22);
pub const BG_PANEL: Color32 = Color32::from_rgb(21, 26, 34);
pub const BG_SURFACE: Color32 = Color32::from_rgb(30, 37, 48);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(42, 51, 66);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(230, 237, 243);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(139, 148, 158);
pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(79, 140, 255);
pub const ACCENT_SECONDARY: Color32 = Color32::from_rgb(56, 189, 248);

pub fn apply(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_SURFACE;
    visuals.extreme_bg_color = BG_CANVAS;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.selection.bg_fill = ACCENT_PRIMARY.gamma_multiply(0.32);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);

    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.rounding = Rounding::same(6.0);

    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.rounding = Rounding::same(6.0);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(39, 48, 62);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);
    visuals.widgets.hovered.rounding = Rounding::same(6.0);

    visuals.widgets.active.bg_fill = Color32::from_rgb(45, 58, 78);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_SECONDARY);
    visuals.widgets.active.rounding = Rounding::same(6.0);

    ctx.set_visuals(visuals);
}
