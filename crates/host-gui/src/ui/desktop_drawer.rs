use egui::{Align, Frame, Layout, Margin, RichText, CornerRadius, Stroke};

use crate::state::AppState;
use crate::ui::theme;

pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    egui::Panel::right("hostcode_desktop_control_drawer")
        .resizable(true)
        .default_size(280.0)
        .size_range(240.0..=380.0)
        .frame(
            Frame::NONE
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .inner_margin(Margin::same(12)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Desktop Control").strong().size(14.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Close").clicked() {
                        state.layout.desktop_drawer_open = false;
                        state.mark_layout_dirty();
                    }
                    ui.label(RichText::new("RESERVED").small().color(theme::TEXT_MUTED));
                });
            });
            ui.separator();

            Frame::NONE
                .fill(theme::BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("Status: {}", state.desktop_control.status_label))
                            .strong(),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(state.desktop_control.summary)
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(6.0);
                    let flag_text = if state.desktop_control.feature_compiled {
                        "Feature gate: desktop-control (stubbed / off)"
                    } else {
                        "Feature gate: off (default)"
                    };
                    ui.label(
                        RichText::new(flag_text)
                            .monospace()
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                });

            ui.add_space(12.0);
            ui.label(RichText::new("Reserved Architecture Boundary").strong());
            ui.add_space(4.0);
            ui.label(
                RichText::new("• Provider trait: crates/host-gui/src/desktop_control/mod.rs")
                    .small()
                    .color(theme::TEXT_MUTED),
            );
            ui.label(
                RichText::new("• Planned OS gates: Windows UIA · macOS TCC · Linux XDG Portal")
                    .small()
                    .color(theme::TEXT_MUTED),
            );
            ui.label(
                RichText::new("• Planned safety: per-action approval + kill switch")
                    .small()
                    .color(theme::TEXT_MUTED),
            );

            ui.add_space(14.0);
            ui.add_enabled(
                false,
                egui::Button::new("Start Control Session (Disabled)"),
            );
            ui.add_space(4.0);
            ui.add_enabled(
                false,
                egui::Button::new("Dry-Run Action Preview (Disabled)"),
            );
        });
}
