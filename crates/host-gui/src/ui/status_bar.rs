use egui::{Align, Frame, Layout, Margin, RichText, Stroke};

use crate::platform;
use crate::state::AppState;
use crate::ui::theme;

pub fn render(ctx: &egui::Context, state: &mut AppState) {
    egui::TopBottomPanel::bottom("hostcode_statusbar")
        .exact_height(26.0)
        .frame(
            Frame::none()
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                .inner_margin(Margin::symmetric(12.0, 4.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let runtime_text = if state.agent_busy {
                    "Runtime: Agent Busy"
                } else {
                    "Runtime: Ready"
                };
                ui.label(RichText::new(runtime_text).small().color(theme::TEXT_MUTED));
                ui.separator();
                if let Some(tab) = state.active_tab() {
                    let lines = tab.content.lines().count();
                    ui.label(
                        RichText::new(format!("{} \u{b7} {} lines", tab.path, lines))
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                } else {
                    ui.label(
                        RichText::new("No active buffer")
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                }
                if let Some(notice) = &state.status_notice {
                    ui.separator();
                    ui.label(RichText::new(notice).small().color(theme::ACCENT_SECONDARY));
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(platform::os_label())
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                    ui.separator();
                    if ui
                        .small_button(format!(
                            "Desktop Control: {}",
                            state.desktop_control.status_label
                        ))
                        .on_hover_text("Toggle reserved Desktop Control drawer")
                        .clicked()
                    {
                        state.layout.desktop_drawer_open = !state.layout.desktop_drawer_open;
                        state.mark_layout_dirty();
                    }
                });
            });
        });
}
