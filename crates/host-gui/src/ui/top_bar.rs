use egui::{
    Align, Color32, Frame, Layout, Margin, PointerButton, RichText, Sense, Stroke, ViewportCommand,
};

use crate::platform;
use crate::state::{AppState, WorkspaceMode};
use crate::ui::theme;

pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    let cmd_key = platform::cmd_key_label();

    egui::Panel::top("hostcode_topbar")
        .exact_size(46.0)
        .frame(
            Frame::NONE
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .inner_margin(Margin {
                    left: platform::top_bar_left_inset() as i8,
                    right: 14,
                    top: 8,
                    bottom: 8,
                }),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                // Native-style menu bar (File / View / Help) like a
                // Windows/Linux desktop app; on macOS it sits next to
                // the traffic lights since eframe has no native menu bar.
                ui.menu_button("File", |ui| {
                    if ui.button("Quit").clicked() {
                        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                        ui.close();
                    }
                });
                ui.menu_button("View", |ui| {
                    if ui.button("Toggle Sidebar").clicked() {
                        state.layout.sidebar_open = !state.layout.sidebar_open;
                        state.mark_layout_dirty();
                        ui.close();
                    }
                    if ui.button("Toggle Terminal").clicked() {
                        state.layout.terminal_open = !state.layout.terminal_open;
                        state.mark_layout_dirty();
                        ui.close();
                    }
                    ui.separator();
                    for (label, mode) in [
                        ("Split", WorkspaceMode::Split),
                        ("Code", WorkspaceMode::EditorOnly),
                        ("🤖 Agent", WorkspaceMode::AgentOnly),
                        ("Agents Hub", WorkspaceMode::Agents),
                        ("Downloads", WorkspaceMode::Downloads),
                    ] {
                        if ui.button(label).clicked() {
                            state.layout.workspace_mode = mode;
                            state.mark_layout_dirty();
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Help", |ui| {
                    ui.label(format!("HostCode · {}", platform::os_label()));
                    ui.label("Native window, theme and font follow your OS.");
                });
                ui.separator();
                ui.label(
                    RichText::new("HostCode")
                        .strong()
                        .size(15.5)
                        .color(theme::TEXT_PRIMARY),
                );
                ui.separator();
                ui.label(RichText::new(&state.workspace_name).color(theme::TEXT_MUTED));
                ui.add_space(6.0);

                let trust_label = if state.workspace_trusted {
                    RichText::new("Trusted")
                        .small()
                        .color(Color32::from_rgb(74, 222, 128))
                } else {
                    RichText::new("Untrusted")
                        .small()
                        .color(Color32::from_rgb(250, 204, 21))
                };
                if ui
                    .selectable_label(state.workspace_trusted, trust_label)
                    .on_hover_text(
                        "Toggle explicit workspace trust (required for terminal commands and live agent calls)",
                    )
                    .clicked()
                {
                    state.workspace_trusted = !state.workspace_trusted;
                    state.status_notice = Some(if state.workspace_trusted {
                        "Workspace trust granted".into()
                    } else {
                        "Workspace trust revoked (fail-closed)".into()
                    });
                }

                ui.add_space(10.0);

                let prev_mode = state.layout.workspace_mode;
                ui.selectable_value(&mut state.layout.workspace_mode, WorkspaceMode::Home, "🏠 Home");
                ui.selectable_value(&mut state.layout.workspace_mode, WorkspaceMode::Split, "Editor + Agent")
                    .on_hover_text(format!("{}+1", cmd_key));
                ui.selectable_value(
                    &mut state.layout.workspace_mode,
                    WorkspaceMode::EditorOnly,
                    "Editor",
                )
                .on_hover_text(format!("{}+2", cmd_key));
                ui.selectable_value(
                    &mut state.layout.workspace_mode,
                    WorkspaceMode::AgentOnly,
                    "Agent",
                )
                .on_hover_text(format!("{}+3", cmd_key));
                ui.selectable_value(
                    &mut state.layout.workspace_mode,
                    WorkspaceMode::Agents,
                    "Agents Hub",
                )
                .on_hover_text(format!("{}+4", cmd_key));

                let dl_active = state.active_downloads_count();
                let dl_label = if dl_active > 0 {
                    format!("Downloads ({})", dl_active)
                } else {
                    "Downloads".into()
                };
                ui.selectable_value(
                    &mut state.layout.workspace_mode,
                    WorkspaceMode::Downloads,
                    dl_label,
                )
                .on_hover_text(format!("{}+5", cmd_key));
                ui.selectable_value(
                    &mut state.layout.workspace_mode,
                    WorkspaceMode::Research,
                    "Browser / Research",
                )
                .on_hover_text(format!("{}+6", cmd_key));

                if state.layout.workspace_mode != prev_mode {
                    state.mark_layout_dirty();
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .selectable_label(state.layout.desktop_drawer_open, "Desktop Control")
                        .on_hover_text(format!(
                            "Inspect reserved Desktop Control slot (OFF by default · {}+Shift+D)",
                            cmd_key
                        ))
                        .clicked()
                    {
                        state.layout.desktop_drawer_open = !state.layout.desktop_drawer_open;
                        state.mark_layout_dirty();
                    }

                    if ui
                        .selectable_label(state.layout.terminal_open, "💻 Terminal")
                        .on_hover_text(format!("Toggle terminal panel ({}+J)", cmd_key))
                        .clicked()
                    {
                        state.layout.terminal_open = !state.layout.terminal_open;
                        state.mark_layout_dirty();
                    }

                    if ui
                        .selectable_label(state.layout.sidebar_open, "Sidebar")
                        .on_hover_text(format!("Toggle sidebar ({}+B)", cmd_key))
                        .clicked()
                    {
                        state.layout.sidebar_open = !state.layout.sidebar_open;
                        state.mark_layout_dirty();
                    }

                    if platform::supports_custom_titlebar_drag() {
                        let drag_space = ui.available_size();
                        if drag_space.x > 8.0 {
                            let resp = ui.allocate_response(drag_space, Sense::drag());
                            if resp.drag_started_by(PointerButton::Primary) {
                                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                            }
                        }
                    }
                });
            });
        });
}
