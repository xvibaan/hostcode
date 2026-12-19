use egui::{Frame, Margin, RichText, ScrollArea, Stroke};

use crate::state::{AppState, SidebarTab};
use crate::ui::theme;

pub fn render(ctx: &egui::Context, state: &mut AppState) {
    egui::SidePanel::left("hostcode_sidebar")
        .resizable(true)
        .default_width(238.0)
        .width_range(190.0..=380.0)
        .frame(
            Frame::none()
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                .inner_margin(Margin::same(10.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let prev = state.layout.sidebar_tab;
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
                if state.layout.sidebar_tab != prev {
                    state.mark_layout_dirty();
                }
            });
            ui.separator();

            ScrollArea::vertical().show(ui, |ui| match state.layout.sidebar_tab {
                SidebarTab::Files => render_files(ui, state),
                SidebarTab::Sessions => render_sessions(ui, state),
                SidebarTab::Capabilities => render_capabilities(ui, state),
            });
        });
}

fn render_files(ui: &mut egui::Ui, state: &mut AppState) {
    ui.label(RichText::new("WORKSPACE").small().color(theme::TEXT_MUTED));
    ui.add_space(4.0);
    ui.label(RichText::new("crates/").color(theme::TEXT_PRIMARY));
    ui.label(RichText::new("  host-gui/").color(theme::TEXT_MUTED));

    let mut clicked: Option<usize> = None;
    for (idx, tab) in state.tabs.iter().enumerate() {
        let is_active = idx == state.active_tab_index;
        let label = if tab.dirty {
            format!("\u{2022} {}", tab.path)
        } else {
            format!("  {}", tab.path)
        };
        if ui.selectable_label(is_active, label).clicked() {
            clicked = Some(idx);
        }
    }
    if let Some(idx) = clicked {
        state.active_tab_index = idx;
    }

    ui.add_space(8.0);
    if ui.button("+ New tab").clicked() {
        state.open_new_tab();
    }
}

fn render_sessions(ui: &mut egui::Ui, state: &mut AppState) {
    ui.label(RichText::new("AGENT SESSIONS").small().color(theme::TEXT_MUTED));
    ui.add_space(4.0);
    let mut clicked: Option<usize> = None;
    for (idx, session) in state.sessions.iter().enumerate() {
        if ui
            .selectable_label(idx == state.active_session_index, session)
            .clicked()
        {
            clicked = Some(idx);
        }
    }
    if let Some(idx) = clicked {
        state.active_session_index = idx;
        state.status_notice = Some(format!("Session: {}", state.sessions[idx]));
    }
    ui.add_space(8.0);
    if ui.button("+ New session").clicked() {
        let n = state.sessions.len() + 1;
        state.sessions.push(format!("Session {}", n));
        state.active_session_index = state.sessions.len() - 1;
    }
}

fn render_capabilities(ui: &mut egui::Ui, state: &mut AppState) {
    ui.label(RichText::new("CAPABILITY SLOTS").small().color(theme::TEXT_MUTED));
    ui.add_space(6.0);

    Frame::none()
        .fill(theme::BG_SURFACE)
        .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
        .rounding(8.0)
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Desktop Control").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(state.desktop_control.status_label)
                            .small()
                            .color(theme::ACCENT_SECONDARY),
                    );
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(state.desktop_control.summary)
                    .small()
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(8.0);
            if ui.button("Open reserved drawer").clicked() {
                state.layout.desktop_drawer_open = true;
                state.mark_layout_dirty();
            }
        });
}
