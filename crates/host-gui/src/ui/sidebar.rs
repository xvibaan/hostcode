use egui::{Frame, Margin, RichText, Rounding, ScrollArea, Stroke};

use crate::platform;
use crate::state::{AppState, SidebarTab};
use crate::ui::theme;

pub fn render(ctx: &egui::Context, state: &mut AppState) {
    let cmd_key = platform::cmd_key_label();

    egui::SidePanel::left("hostcode_sidebar")
        .resizable(true)
        .default_width(235.0)
        .width_range(185.0..=360.0)
        .frame(
            Frame::none()
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                .inner_margin(Margin::same(10.0)),
        )
        .show(ctx, |ui| {
            let prev_tab = state.layout.sidebar_tab;
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.layout.sidebar_tab, SidebarTab::Files, "Files");
                ui.selectable_value(
                    &mut state.layout.sidebar_tab,
                    SidebarTab::Sessions,
                    "Sessions",
                );
                ui.selectable_value(
                    &mut state.layout.sidebar_tab,
                    SidebarTab::Capabilities,
                    "Slots",
                );
            });
            if state.layout.sidebar_tab != prev_tab {
                state.mark_layout_dirty();
            }

            ui.separator();

            ScrollArea::vertical()
                .id_salt("hostcode_sidebar_scroll")
                .show(ui, |ui| match state.layout.sidebar_tab {
                    SidebarTab::Files => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("OPEN BUFFERS").small().color(theme::TEXT_MUTED));
                            if ui
                                .small_button("+ New")
                                .on_hover_text(format!("New tab ({}+N)", cmd_key))
                                .clicked()
                            {
                                state.open_new_tab();
                            }
                        });
                        ui.add_space(6.0);

                        let mut selected_idx = None;
                        for (idx, tab) in state.tabs.iter().enumerate() {
                            let is_active = idx == state.active_tab_index;
                            let label = if tab.dirty {
                                format!("{} *", tab.path)
                            } else {
                                tab.path.clone()
                            };
                            if ui.selectable_label(is_active, label).clicked() {
                                selected_idx = Some(idx);
                            }
                        }
                        if let Some(idx) = selected_idx {
                            state.active_tab_index = idx;
                        }
                    }
                    SidebarTab::Sessions => {
                        ui.label(RichText::new("AGENT SESSIONS").small().color(theme::TEXT_MUTED));
                        ui.add_space(6.0);
                        for (idx, session) in state.sessions.iter().enumerate() {
                            let is_active = idx == state.active_session_index;
                            if ui.selectable_label(is_active, session).clicked() {
                                state.active_session_index = idx;
                            }
                        }
                    }
                    SidebarTab::Capabilities => {
                        ui.label(RichText::new("EXTENSION SLOTS").small().color(theme::TEXT_MUTED));
                        ui.add_space(6.0);

                        Frame::none()
                            .fill(theme::BG_SURFACE)
                            .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                            .rounding(Rounding::same(6.0))
                            .inner_margin(Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new("Desktop Control").strong());
                                ui.label(
                                    RichText::new(format!(
                                        "Status: {} (Reserved)",
                                        state.desktop_control.status_label
                                    ))
                                    .small()
                                    .color(theme::TEXT_MUTED),
                                );
                                ui.add_space(4.0);
                                if ui.small_button("Inspect Slot").clicked() {
                                    state.layout.desktop_drawer_open = true;
                                    state.mark_layout_dirty();
                                }
                            });
                    }
                });
        });
}
