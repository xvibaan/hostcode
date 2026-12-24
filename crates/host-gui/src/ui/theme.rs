use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, RichText,
    Spacing, Stroke, TextStyle, Ui, Vec2, Visuals,
};

use crate::platform;

// Antigravity Obsidian + Orbital Indigo/Cyan palette
pub const BG_CANVAS: Color32 = Color32::from_rgb(11, 14, 20);
pub const BG_PANEL: Color32 = Color32::from_rgb(16, 20, 29);
pub const BG_SURFACE: Color32 = Color32::from_rgb(22, 27, 38);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(28, 35, 51);
pub const BG_USER_BUBBLE: Color32 = Color32::from_rgb(30, 39, 64);
pub const BG_HOVER: Color32 = Color32::from_rgb(34, 42, 58);

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(35, 43, 59);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(52, 65, 90);
pub const BORDER_ACCENT: Color32 = Color32::from_rgb(86, 114, 214);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 240, 248);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(186, 198, 218);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(132, 147, 173);

pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(110, 139, 255);
pub const ACCENT_SECONDARY: Color32 = Color32::from_rgb(56, 189, 248);
pub const SUCCESS: Color32 = Color32::from_rgb(52, 211, 153);
pub const WARNING: Color32 = Color32::from_rgb(251, 191, 36);
pub const DANGER: Color32 = Color32::from_rgb(248, 113, 113);

/// Load the OS native UI font (Segoe UI / SF / DejaVu-Noto) when present
/// so text looks like a native app on each platform.
fn apply_system_font(ctx: &egui::Context) {
    for path in platform::system_font_paths() {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = FontDefinitions::default();
            fonts.font_data.insert(
                "hostcode-system".to_owned(),
                Arc::new(FontData::from_owned(bytes)),
            );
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
    // Keep Antigravity's obsidian dark surfaces consistent across platforms.
    ctx.set_theme(egui::ThemePreference::Dark);

    let (ar, ag, ab) = platform::accent_rgb();
    let platform_accent = Color32::from_rgb(ar, ag, ab);
    let radius = CornerRadius::same((platform::corner_radius() as u8).max(8));
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_SURFACE;
    visuals.extreme_bg_color = BG_CANVAS;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.override_text_color = Some(TEXT_PRIMARY);

    visuals.selection.bg_fill = platform_accent.gamma_multiply(0.28);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);

    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.corner_radius = radius;

    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.corner_radius = radius;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.hovered.corner_radius = radius;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.widgets.active.bg_fill = BG_USER_BUBBLE;
    visuals.widgets.active.weak_bg_fill = BG_USER_BUBBLE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);
    visuals.widgets.active.corner_radius = radius;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.widgets.open.bg_fill = BG_ELEVATED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER_ACCENT);
    visuals.widgets.open.corner_radius = radius;

    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(150),
    };
    visuals.window_shadow = egui::Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(170),
    };

    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing = Spacing {
            item_spacing: Vec2::new(8.0, 6.0),
            button_padding: Vec2::new(10.0, 5.0),
            menu_margin: Margin::same(8),
            indent: 14.0,
            interact_size: Vec2::new(36.0, 26.0),
            ..style.spacing
        };
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(13.5));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(12.5));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(11.5));
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(17.5));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.5));
    });
}

/// Reusable Antigravity elevated card container.
pub fn card_frame() -> Frame {
    Frame::NONE
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
}

/// Floating bottom composer card container with subtle accent border when focused.
pub fn composer_frame(focused: bool) -> Frame {
    let border = if focused {
        BORDER_ACCENT
    } else {
        BORDER_STRONG
    };
    Frame::NONE
        .fill(BG_ELEVATED)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(12, 10))
}

/// Compact rounded status pill badge (e.g., Trusted, Ready, Active count).
pub fn status_pill(ui: &mut Ui, text: &str, color: Color32) {
    Frame::NONE
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().strong().color(color));
        });
}

/// Small uppercase Antigravity section kicker label.
pub fn section_kicker(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).small().strong().color(TEXT_MUTED));
}
