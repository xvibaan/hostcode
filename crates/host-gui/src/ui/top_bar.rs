use egui::{
    Align, CornerRadius, Frame, Layout, Margin, PointerButton, RichText, Sense, Stroke,
    ViewportCommand,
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
                    top: 7,
                    bottom: 7,
                }),
        )
        .show(ui, |ui| {
            // Responsive tiers: at narrow (e.g. RDP) widths the left
            // segmented switcher and the right-hand controls used to
            // overlap (Browser / Ctrl+K / Terminal). Hide or shorten
            // lower-priority labels instead of letting them collide.
            let bar_width = ui.available_width();
            let compact = bar_width < 1180.0;
            let narrow = bar_width < 980.0;
            let very_narrow = bar_width < 820.0;
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = if narrow { 4.0 } else { 6.0 };
                // Sidebar collapse button (Antigravity top-left anchor)
                if ui
                    .selectable_label(state.layout.sidebar_open, "◧")
                    .on_hover_text(format!("Toggle Sidebar ({}+B)", cmd_key))
                    .clicked()
                {
                    state.layout.sidebar_open = !state.layout.sidebar_open;
                    state.mark_layout_dirty();
                }

                // Compact desktop menu bar
                if !narrow {
                ui.menu_button("File", |ui| {
                    if ui.button("New Conversation").clicked() {
                        state.create_new_session();
                        ui.close();
                    }
                    if ui.button("New File Tab").clicked() {
                        state.open_new_tab();
                        ui.close();
                    }
                    if ui.button("Open File...").clicked() {
                        state.open_file_dialog();
                        ui.close();
                    }
                    if ui.button("Open Workspace Folder...").clicked() {
                        state.open_folder_dialog();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Quit").clicked() {
                        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                        ui.close();
                    }
                });
                }
                ui.menu_button("View", |ui| {
                    if ui.button(format!("Command Palette ({}+K)", cmd_key)).clicked() {
                        state.command_palette_open = true;
                        ui.close();
                    }
                    if ui.button(format!("Toggle Sidebar ({}+B)", cmd_key)).clicked() {
                        state.layout.sidebar_open = !state.layout.sidebar_open;
                        state.mark_layout_dirty();
                        ui.close();
                    }
                    if ui
                        .button(format!("Toggle Overview Panel ({}+Shift+O)", cmd_key))
                        .clicked()
                    {
                        state.layout.overview_open = !state.layout.overview_open;
                        state.mark_layout_dirty();
                        ui.close();
                    }
                    if ui.button(format!("Toggle Terminal ({}+J)", cmd_key)).clicked() {
                        state.layout.terminal_open = !state.layout.terminal_open;
                        state.mark_layout_dirty();
                        ui.close();
                    }
                    ui.separator();
                    for (label, mode) in [
                        ("Split IDE", WorkspaceMode::Split),
                        ("Agent Canvas", WorkspaceMode::AgentOnly),
                        ("Editor Only", WorkspaceMode::EditorOnly),
                        ("Swarm / Agents", WorkspaceMode::Agents),
                        ("Browser / Research", WorkspaceMode::Research),
                        ("Models / Downloads", WorkspaceMode::Downloads),
                    ] {
                        if ui.button(label).clicked() {
                            state.layout.workspace_mode = mode;
                            state.mark_layout_dirty();
                            ui.close();
                        }
                    }
                });
                if !compact {
                ui.menu_button("Help", |ui| {
                    ui.label(format!("HostCode · {}", platform::os_label()));
                    ui.label("Native Rust GUI · Antigravity-style workspace.");
                });
                }

                ui.add_space(4.0);
                ui.label(
                    RichText::new(if very_narrow { "◈" } else { "◈ HostCode" })
                        .strong()
                        .size(14.5)
                        .color(theme::TEXT_PRIMARY),
                );
                if !compact {
                    ui.label(RichText::new("/").color(theme::BORDER_STRONG));
                    let ws_label: String = if state.workspace_name.chars().count() > 18 {
                        format!(
                            "{}…",
                            state.workspace_name.chars().take(17).collect::<String>()
                        )
                    } else {
                        state.workspace_name.clone()
                    };
                    if ui
                        .button(RichText::new(ws_label).color(theme::TEXT_SECONDARY))
                        .on_hover_text(format!(
                            "Switch workspace folder ({})",
                            state.workspace_name
                        ))
                        .clicked()
                    {
                        state.open_folder_dialog();
                    }
                }

                // Interactive Trust Shield Pill
                let (trust_text, trust_color) = if state.workspace_trusted {
                    (if narrow { "●" } else { "● Trusted" }, theme::SUCCESS)
                } else {
                    (if narrow { "▲" } else { "▲ Untrusted" }, theme::WARNING)
                };
                let trust_resp = Frame::NONE
                    .fill(trust_color.gamma_multiply(0.14))
                    .stroke(Stroke::new(1.0_f32, trust_color.gamma_multiply(0.45)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.label(RichText::new(trust_text).small().strong().color(trust_color));
                    })
                    .response
                    .interact(Sense::click())
                    .on_hover_text(
                        "Toggle explicit workspace trust (required for terminal commands and live agent calls)",
                    );
                if trust_resp.clicked() {
                    state.workspace_trusted = !state.workspace_trusted;
                    state.status_notice = Some(if state.workspace_trusted {
                        "Workspace trust granted".into()
                    } else {
                        "Workspace trust revoked (fail-closed)".into()
                    });
                }

                ui.add_space(8.0);

                // Antigravity Segmented View Switcher Pill Container
                let prev_mode = state.layout.workspace_mode;
                Frame::NONE
                    .fill(theme::BG_CANVAS)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(4, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            ui.selectable_value(
                                &mut state.layout.workspace_mode,
                                WorkspaceMode::Split,
                                "Split",
                            )
                            .on_hover_text(format!("Editor + Agent ({}+1)", cmd_key));
                            ui.selectable_value(
                                &mut state.layout.workspace_mode,
                                WorkspaceMode::AgentOnly,
                                "Agent",
                            )
                            .on_hover_text(format!("Antigravity Agent Canvas ({}+3)", cmd_key));
                            ui.selectable_value(
                                &mut state.layout.workspace_mode,
                                WorkspaceMode::EditorOnly,
                                if very_narrow { "Edit" } else { "Editor" },
                            )
                            .on_hover_text(format!("Code Editor ({}+2)", cmd_key));
                            ui.selectable_value(
                                &mut state.layout.workspace_mode,
                                WorkspaceMode::Agents,
                                "Swarm",
                            )
                            .on_hover_text(format!("Agents & Missions Hub ({}+4)", cmd_key));
                            ui.selectable_value(
                                &mut state.layout.workspace_mode,
                                WorkspaceMode::Research,
                                if narrow { "Web" } else { "Browser" },
                            )
                            .on_hover_text(format!("Read-Only Web Browser ({}+6)", cmd_key));

                            let dl_active = state.active_downloads_count();
                            let dl_label = if dl_active > 0 {
                                format!("Models ({})", dl_active)
                            } else if very_narrow {
                                "Model".into()
                            } else {
                                "Models".into()
                            };
                            ui.selectable_value(
                                &mut state.layout.workspace_mode,
                                WorkspaceMode::Downloads,
                                dl_label,
                            )
                            .on_hover_text(format!("Models & Downloads ({}+5)", cmd_key));
                        });
                    });

                if state.layout.workspace_mode != prev_mode {
                    state.mark_layout_dirty();
                }

                // Right-aligned Antigravity Controls
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = if narrow { 4.0 } else { 6.0 };
                    if !compact
                        && ui
                        .selectable_label(state.layout.desktop_drawer_open, "Desktop")
                        .on_hover_text(format!(
                            "Reserved Desktop Control slot (OFF by default · {}+Shift+D)",
                            cmd_key
                        ))
                        .clicked()
                    {
                        state.layout.desktop_drawer_open = !state.layout.desktop_drawer_open;
                        state.mark_layout_dirty();
                    }

                    if !narrow
                        && ui
                        .selectable_label(state.layout.overview_open, "Overview")
                        .on_hover_text(format!("Toggle Overview side panel ({}+Shift+O)", cmd_key))
                        .clicked()
                    {
                        state.layout.overview_open = !state.layout.overview_open;
                        state.mark_layout_dirty();
                    }

                    if ui
                        .selectable_label(state.layout.terminal_open, "Terminal")
                        .on_hover_text(format!("Toggle terminal panel ({}+J)", cmd_key))
                        .clicked()
                    {
                        state.layout.terminal_open = !state.layout.terminal_open;
                        state.mark_layout_dirty();
                    }

                    // Command Palette Pill Button
                    let palette_btn = egui::Button::new(
                        RichText::new(if narrow {
                            format!("{}+K", cmd_key)
                        } else {
                            format!("⌘ {}+K", cmd_key)
                        })
                            .small()
                            .color(theme::TEXT_SECONDARY),
                    )
                    .fill(theme::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(8));
                    if ui
                        .add(palette_btn)
                        .on_hover_text("Open Command Palette")
                        .clicked()
                    {
                        state.command_palette_open = !state.command_palette_open;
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
