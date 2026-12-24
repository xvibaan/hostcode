use egui::{Align, Frame, Layout, Margin, RichText, Stroke};

use crate::state::AppState;
use crate::ui::theme;

pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    egui::Panel::bottom("hostcode_statusbar")
        .exact_size(28.0)
        .frame(
            Frame::NONE
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .inner_margin(Margin::symmetric(14, 5)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let (dot_color, runtime_text) = if state.agent_busy {
                    (theme::ACCENT_PRIMARY, "Agent Working")
                } else if state.terminal_busy {
                    (theme::ACCENT_SECONDARY, "Terminal Running")
                } else if state.active_downloads_count() > 0 {
                    (theme::WARNING, "Downloading")
                } else {
                    (theme::SUCCESS, "Ready")
                };
                ui.label(RichText::new("●").small().color(dot_color));
                ui.label(
                    RichText::new(runtime_text)
                        .small()
                        .strong()
                        .color(theme::TEXT_SECONDARY),
                );
                ui.separator();

                if let Some(tab) = state.active_tab() {
                    let lines = tab.content.lines().count();
                    let disp = tab.display_path(&state.workspace_root);
                    let dirty_mark = if tab.dirty { " ●" } else { "" };
                    ui.label(
                        RichText::new(format!("{}{} · {} lines", disp, dirty_mark, lines))
                            .monospace()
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
                    ui.label(
                        RichText::new(notice)
                            .small()
                            .color(theme::ACCENT_SECONDARY),
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(&state.renderer_label)
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!(
                            "{} / {}",
                            state.agent_provider_id, state.agent_model
                        ))
                        .monospace()
                        .small()
                        .color(theme::TEXT_SECONDARY),
                    );
                    ui.separator();
                    if ui
                        .small_button(format!(
                            "Desktop: {}",
                            state.desktop_control.status_label
                        ))
                        .on_hover_text("Toggle reserved Desktop Control drawer (disabled)")
                        .clicked()
                    {
                        state.layout.desktop_drawer_open = !state.layout.desktop_drawer_open;
                        state.mark_layout_dirty();
                    }
                });
            });
        });
}
