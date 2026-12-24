use egui::{
    Align, Color32, CornerRadius, Frame, Key, Layout, Margin, RichText, ScrollArea, Stroke,
    TextEdit,
};

use crate::editor_io::resolve_user_path;
use crate::platform;
use crate::runtime::{AgentRunMode, UiCommand};
use crate::state::{AppState, ChatMessage, FileDialogKind, WorkspaceMode};
use crate::ui::{agents_panel, downloads_panel, research_panel, theme};

pub fn render(ui: &mut egui::Ui, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    egui::CentralPanel::default()
        .frame(
            Frame::NONE
                .fill(theme::BG_CANVAS)
                .inner_margin(Margin::same(12)),
        )
        .show(ui, |ui| match state.layout.workspace_mode {
            WorkspaceMode::EditorOnly => render_editor_pane(ui, state),
            WorkspaceMode::AgentOnly => render_agent_pane(ui, state, commands),
            WorkspaceMode::Agents => agents_panel::render(ui, state, commands),
            WorkspaceMode::Downloads => downloads_panel::render(ui, state, commands),
            WorkspaceMode::Research => research_panel::render(ui, state, commands),
            WorkspaceMode::Split => {
                egui::Panel::right("hostcode_agent_split")
                    .resizable(true)
                    .default_size(440.0)
                    .size_range(320.0..=720.0)
                    .frame(
                        Frame::NONE
                            .fill(theme::BG_PANEL)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(14)),
                    )
                    .show(ui, |ui| {
                        render_agent_pane(ui, state, commands);
                    });

                egui::CentralPanel::default()
                    .frame(
                        Frame::NONE
                            .fill(theme::BG_PANEL)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(12)),
                    )
                    .show(ui, |ui| {
                        render_editor_pane(ui, state);
                    });
            }
        });

    render_file_dialog(ui, state);
    render_close_confirm_dialog(ui, state);
}

fn render_editor_pane(ui: &mut egui::Ui, state: &mut AppState) {
    let cmd_key = platform::cmd_key_label();
    let mut tab_to_select: Option<usize> = None;
    let mut tab_to_close: Option<usize> = None;

    // Antigravity-style clean tab strip
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (idx, tab) in state.tabs.iter().enumerate() {
            let is_active = idx == state.active_tab_index;
            let title = if tab.dirty {
                format!("● {}", tab.title)
            } else {
                tab.title.clone()
            };

            let fill = if is_active {
                theme::BG_ELEVATED
            } else {
                theme::BG_SURFACE
            };
            let stroke = if is_active {
                Stroke::new(1.0_f32, theme::BORDER_ACCENT)
            } else {
                Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
            };

            Frame::NONE
                .fill(fill)
                .stroke(stroke)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let text_color = if is_active {
                            theme::TEXT_PRIMARY
                        } else {
                            theme::TEXT_MUTED
                        };
                        if ui
                            .selectable_label(false, RichText::new(title).color(text_color))
                            .clicked()
                        {
                            tab_to_select = Some(idx);
                        }
                        if ui.small_button("×").on_hover_text("Close tab").clicked() {
                            tab_to_close = Some(idx);
                        }
                    });
                });
        }

        if ui
            .small_button("+")
            .on_hover_text(format!("New tab ({}+N)", cmd_key))
            .clicked()
        {
            state.open_new_tab();
        }
    });

    if let Some(idx) = tab_to_select {
        state.active_tab_index = idx;
    }
    if let Some(idx) = tab_to_close {
        state.request_close_tab(idx);
    }

    ui.add_space(6.0);

    // Breadcrumb & File Actions Bar
    let workspace_root = state.workspace_root.clone();
    let active_disp = state
        .active_tab()
        .map(|t| (t.display_path(&workspace_root), t.dirty, t.path.is_some()));

    ui.horizontal(|ui| {
        if let Some((disp, dirty, _)) = &active_disp {
            ui.label(
                RichText::new(format!("{} › {}", state.workspace_name, disp))
                    .monospace()
                    .small()
                    .color(theme::TEXT_MUTED),
            );
            if *dirty {
                theme::status_pill(ui, "Unsaved", theme::WARNING);
            } else {
                theme::status_pill(ui, "Saved", theme::SUCCESS);
            }
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let has_disk_path = active_disp.as_ref().map(|t| t.2).unwrap_or(false);
            if ui
                .add_enabled(has_disk_path, egui::Button::new("Reload").small())
                .on_hover_text("Reload file from disk")
                .clicked()
            {
                if let Err(err) = state.reload_active_tab() {
                    state.status_notice = Some(err);
                }
            }
            let has_tab = active_disp.is_some();
            if ui
                .add_enabled(has_tab, egui::Button::new("Save As").small())
                .on_hover_text(format!("Save to a new path ({}+Shift+S)", cmd_key))
                .clicked()
            {
                let idx = state.active_tab_index;
                state.open_save_as_dialog(idx);
            }
            if ui
                .add_enabled(has_tab, egui::Button::new("Save").small())
                .on_hover_text(format!("Save to disk ({}+S)", cmd_key))
                .clicked()
            {
                let _ = state.save_active_tab();
            }
            if ui
                .small_button("Open")
                .on_hover_text(format!("Open file from disk ({}+O)", cmd_key))
                .clicked()
            {
                state.open_file_dialog();
            }
        });
    });

    ui.add_space(4.0);
    ui.separator();

    if let Some(tab) = state.active_tab_mut() {
        if let Some(err) = &tab.last_error {
            ui.label(RichText::new(err).small().color(theme::DANGER));
        }

        ui.add_space(4.0);

        Frame::NONE
            .fill(theme::BG_CANVAS)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt(("hostcode_editor_scroll", tab.id))
                    .show(ui, |ui| {
                        let response = ui.add(
                            TextEdit::multiline(&mut tab.content)
                                .code_editor()
                                .frame(Frame::NONE)
                                .lock_focus(true)
                                .desired_rows(30)
                                .desired_width(f32::INFINITY),
                        );
                        if response.changed() {
                            tab.recompute_dirty();
                        }
                    });
            });
    } else {
        ui.vertical_centered(|ui| {
            ui.add_space(48.0);
            ui.label(
                RichText::new("No open buffers")
                    .size(15.0)
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Open File...").clicked() {
                    state.open_file_dialog();
                }
                if ui.button("+ New File Tab").clicked() {
                    state.open_new_tab();
                }
            });
        });
    }
}

fn render_agent_pane(ui: &mut egui::Ui, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    // Conversation Canvas Header
    let session_title = state
        .active_session()
        .map(|s| s.title.clone())
        .unwrap_or_else(|| "Main Session".into());

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("◈")
                .size(15.0)
                .color(theme::ACCENT_PRIMARY),
        );
        ui.label(
            RichText::new(&session_title)
                .strong()
                .size(14.5)
                .color(theme::TEXT_PRIMARY),
        );
        if state.agent_busy {
            theme::status_pill(ui, "Working...", theme::ACCENT_SECONDARY);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button("+ Thread").clicked() {
                state.create_new_session();
            }
            if ui.small_button("Swarm").clicked() {
                state.layout.workspace_mode = WorkspaceMode::Agents;
                state.mark_layout_dirty();
            }
        });
    });

    ui.add_space(6.0);
    ui.separator();

    // Reserve bottom space for docked permission banner (if needed) + floating composer card
    let needs_trust_banner = !state.workspace_trusted && state.agent_mode != AgentRunMode::MissionPlan;
    let slash_reserve = if state.show_slash_menu { 94.0 } else { 0.0 };
    let banner_reserve = if needs_trust_banner { 44.0 } else { 0.0 };
    let composer_reserve = 112.0 + banner_reserve + slash_reserve;
    let stream_height = (ui.available_height() - composer_reserve).max(120.0);

    // Antigravity Conversation Stream
    ScrollArea::vertical()
        .id_salt("hostcode_agent_scroll")
        .max_height(stream_height)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.add_space(6.0);
            if let Some(session) = state.active_session() {
                let avail_w = ui.available_width();
                for (msg_idx, msg) in session.messages.iter().enumerate() {
                    if msg.role == "You" {
                        // Antigravity Signature: Right-Aligned User Message Bubble
                        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                            let bubble_w = (avail_w * 0.78).min(540.0).max(180.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(bubble_w, 0.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    Frame::NONE
                                        .fill(theme::BG_USER_BUBBLE)
                                        .stroke(Stroke::new(1.0_f32, theme::BORDER_ACCENT))
                                        .corner_radius(CornerRadius::same(12))
                                        .inner_margin(Margin::symmetric(12, 9))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(&msg.content)
                                                    .color(theme::TEXT_PRIMARY),
                                            );
                                        });
                                },
                            );
                        });
                    } else {
                        // Left-Aligned Agent / Error Stream Entry
                        let is_err = msg.role == "Error";
                        let header_color = if is_err {
                            theme::DANGER
                        } else {
                            theme::ACCENT_PRIMARY
                        };
                        let border = if is_err {
                            theme::DANGER.gamma_multiply(0.55)
                        } else {
                            theme::BORDER_SUBTLE
                        };

                        Frame::NONE
                            .fill(theme::BG_SURFACE)
                            .stroke(Stroke::new(1.0_f32, border))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(13, 10))
                            .show(ui, |ui| {
                                ui.set_min_width((avail_w - 28.0).max(160.0));
                                ui.horizontal(|ui| {
                                    let icon = if is_err { "▲" } else { "◈" };
                                    ui.label(
                                        RichText::new(format!("{} {}", icon, msg.role))
                                            .small()
                                            .strong()
                                            .color(header_color),
                                    );
                                    if !msg.events.is_empty() {
                                        theme::status_pill(
                                            ui,
                                            &format!("Worked · {} steps", msg.events.len()),
                                            theme::ACCENT_SECONDARY,
                                        );
                                    }
                                });
                                ui.add_space(5.0);
                                ui.label(
                                    RichText::new(&msg.content).color(theme::TEXT_PRIMARY),
                                );

                                // Antigravity Collapsible Action/Trace Row
                                if !msg.events.is_empty() {
                                    ui.add_space(6.0);
                                    ui.push_id(("trace", msg_idx), |ui| {
                                        ui.collapsing(
                                            RichText::new(format!(
                                                "Inspect execution trace ({} events)",
                                                msg.events.len()
                                            ))
                                            .small()
                                            .color(theme::TEXT_MUTED),
                                            |ui| {
                                                Frame::NONE
                                                    .fill(theme::BG_CANVAS)
                                                    .stroke(Stroke::new(
                                                        1.0_f32,
                                                        theme::BORDER_SUBTLE,
                                                    ))
                                                    .corner_radius(CornerRadius::same(8))
                                                    .inner_margin(Margin::same(8))
                                                    .show(ui, |ui| {
                                                        for ev in &msg.events {
                                                            ui.label(
                                                                RichText::new(ev)
                                                                    .monospace()
                                                                    .small()
                                                                    .color(theme::TEXT_MUTED),
                                                            );
                                                        }
                                                    });
                                            },
                                        );
                                    });
                                }
                            });
                    }
                    ui.add_space(8.0);
                }
            }
        });

    ui.add_space(4.0);

    // Docked Permission / Trust Card right above the composer (Antigravity pattern)
    if needs_trust_banner {
        Frame::NONE
            .fill(theme::WARNING.gamma_multiply(0.10))
            .stroke(Stroke::new(1.0_f32, theme::WARNING.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(
                            "▲ Untrusted workspace: live Chat & Tool Loop require Workspace Trust.",
                        )
                        .small()
                        .color(theme::WARNING),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Trust Workspace").clicked() {
                            state.workspace_trusted = true;
                            state.status_notice = Some("Workspace trust granted".into());
                        }
                    });
                });
            });
        ui.add_space(6.0);
    }

    // Optional Slash Command Quick Menu docked above composer
    if state.show_slash_menu {
        Frame::NONE
            .fill(theme::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_ACCENT))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::section_kicker(ui, "SLASH COMMANDS");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            state.show_slash_menu = false;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (cmd, desc) in [
                        ("/plan", "Switch to Mission Plan (Offline)"),
                        ("/chat", "Switch to live Chat"),
                        ("/tools", "Switch to Tool Loop"),
                        ("/test", "Run cargo test --workspace"),
                        ("/status", "Run git status -sb"),
                        ("/clear", "Start new conversation"),
                    ] {
                        if ui.small_button(cmd).on_hover_text(desc).clicked() {
                            apply_slash_shortcut(state, commands, cmd);
                            state.show_slash_menu = false;
                        }
                    }
                });
            });
        ui.add_space(6.0);
    }

    // Antigravity Floating Bottom Composer Card
    let mut trigger_send = false;
    let composer_id = ui.make_persistent_id("antigravity_composer_input");
    let is_focused = ui.ctx().memory(|m| m.has_focus(composer_id));

    theme::composer_frame(is_focused).show(ui, |ui| {
        // Multi-line input area
        let input_resp = ui.add(
            TextEdit::multiline(&mut state.agent_input)
                .id(composer_id)
                .frame(Frame::NONE)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("Ask HostCode Agent, type / for commands, or enter a mission goal..."),
        );

        // Open slash menu automatically if user types a bare "/"
        if state.agent_input.trim() == "/" {
            state.show_slash_menu = true;
        }

        let enter_without_shift = input_resp.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
        if enter_without_shift {
            // Strip the trailing newline inserted by Enter in multiline TextEdit
            if state.agent_input.ends_with('\n') {
                state.agent_input.pop();
            }
            trigger_send = true;
        }

        ui.add_space(6.0);

        // Bottom Composer Toolbar (Context @, Slash /, Mode, Model, Permissions, Send/Stop)
        ui.horizontal_wrapped(|ui| {
            // @ Active File context chip
            let active_label = state
                .active_tab()
                .map(|t| format!("@ {}", t.title))
                .unwrap_or_else(|| "@ no file".into());
            let ctx_color = if state.attach_active_file && state.active_tab().is_some() {
                theme::ACCENT_SECONDARY
            } else {
                theme::TEXT_MUTED
            };
            if ui
                .selectable_label(
                    state.attach_active_file,
                    RichText::new(active_label).small().color(ctx_color),
                )
                .on_hover_text("Attach active editor buffer as context")
                .clicked()
            {
                state.attach_active_file = !state.attach_active_file;
            }

            // / Slash commands toggle
            if ui
                .selectable_label(state.show_slash_menu, RichText::new("/").strong())
                .on_hover_text("Slash commands")
                .clicked()
            {
                state.show_slash_menu = !state.show_slash_menu;
            }

            // Mode selector pill
            egui::ComboBox::from_id_salt("agent_mode_select")
                .selected_text(state.agent_mode.label())
                .width(128.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut state.agent_mode,
                        AgentRunMode::MissionPlan,
                        AgentRunMode::MissionPlan.label(),
                    );
                    ui.selectable_value(
                        &mut state.agent_mode,
                        AgentRunMode::Chat,
                        AgentRunMode::Chat.label(),
                    );
                    ui.selectable_value(
                        &mut state.agent_mode,
                        AgentRunMode::ToolLoop,
                        AgentRunMode::ToolLoop.label(),
                    );
                });

            // Provider selector pill
            egui::ComboBox::from_id_salt("agent_provider_select")
                .selected_text(&state.agent_provider_id)
                .width(96.0)
                .show_ui(ui, |ui| {
                    for spec in host_ai_api::provider::CATALOG {
                        let configured = host_ai_api::provider::is_configured(spec);
                        let label = if configured {
                            format!("{} (ready)", spec.id)
                        } else {
                            format!("{} (no {})", spec.id, spec.env_key)
                        };
                        if ui
                            .selectable_label(state.agent_provider_id == spec.id, label)
                            .clicked()
                        {
                            state.agent_provider_id = spec.id.to_string();
                            state.agent_model = spec.default_model.to_string();
                        }
                    }
                });

            ui.add(
                TextEdit::singleline(&mut state.agent_model)
                    .desired_width(118.0)
                    .hint_text("model"),
            );

            // Compact Permissions menu button (Antigravity per-conversation permissions picker)
            if state.agent_mode != AgentRunMode::Chat {
                let perm_summary = match (
                    state.agent_allow_write,
                    state.agent_allow_run,
                    state.agent_approve_side_effects,
                ) {
                    (false, false, _) => "Perms: Read-Only",
                    (true, false, false) => "Perms: Write",
                    (false, true, false) => "Perms: Run",
                    (true, true, false) => "Perms: Write+Run",
                    (_, _, true) => "Perms: Auto",
                };
                ui.menu_button(RichText::new(perm_summary).small(), |ui| {
                    ui.checkbox(&mut state.agent_allow_write, "Allow File Write");
                    ui.checkbox(&mut state.agent_allow_run, "Allow Command Run");
                    if state.agent_mode == AgentRunMode::ToolLoop {
                        ui.checkbox(
                            &mut state.agent_approve_side_effects,
                            "Auto-Approve Staged Diffs",
                        );
                    }
                });
            }

            // Right-aligned Send / Stop Primary Action Button
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if state.agent_busy {
                    let stop_btn = egui::Button::new(
                        RichText::new("■ Stop").small().strong().color(theme::BG_CANVAS),
                    )
                    .fill(theme::DANGER)
                    .corner_radius(CornerRadius::same(8));
                    if ui.add(stop_btn).clicked() {
                        commands.push(UiCommand::CancelAgent);
                    }
                } else {
                    let can_send = !state.agent_input.trim().is_empty();
                    let send_btn = egui::Button::new(
                        RichText::new("↑ Send")
                            .small()
                            .strong()
                            .color(if can_send {
                                theme::BG_CANVAS
                            } else {
                                theme::TEXT_MUTED
                            }),
                    )
                    .fill(if can_send {
                        theme::ACCENT_PRIMARY
                    } else {
                        theme::BG_SURFACE
                    })
                    .corner_radius(CornerRadius::same(8));
                    if ui.add_enabled(can_send, send_btn).clicked() {
                        trigger_send = true;
                    }
                }
            });
        });
    });

    if trigger_send && !state.agent_busy {
        let trimmed = state.agent_input.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if matches!(
            trimmed.as_str(),
            "/plan" | "/chat" | "/tools" | "/test" | "/status" | "/clear"
        ) {
            state.agent_input.clear();
            state.show_slash_menu = false;
            apply_slash_shortcut(state, commands, &trimmed);
            return;
        }

        let prompt = std::mem::take(&mut state.agent_input);
        state.show_slash_menu = false;
        let (active_file_path, active_file_content) = if state.attach_active_file {
            (
                state
                    .active_tab()
                    .map(|t| t.display_path(&state.workspace_root)),
                state.active_tab().map(|t| t.content.clone()),
            )
        } else {
            (None, None)
        };

        let session_id = state.active_session().map(|s| s.id).unwrap_or(1);
        if let Some(session) = state.active_session_mut() {
            session.messages.push(ChatMessage {
                role: "You".into(),
                content: prompt.clone(),
                events: Vec::new(),
            });
            state.sessions_dirty = true;
        }
        state.agent_busy = true;
        commands.push(UiCommand::SendAgentPrompt {
            session_id,
            prompt,
            provider_id: state.agent_provider_id.clone(),
            model: state.agent_model.clone(),
            workspace_root: state.workspace_root.clone(),
            trusted: state.workspace_trusted,
            allow_write: state.agent_allow_write,
            allow_run: state.agent_allow_run,
            approve_side_effects: state.agent_approve_side_effects,
            active_file_path,
            active_file_content,
            mode: state.agent_mode,
        });
    }
}

fn apply_slash_shortcut(state: &mut AppState, commands: &mut Vec<UiCommand>, cmd: &str) {
    match cmd {
        "/plan" => {
            state.agent_mode = AgentRunMode::MissionPlan;
            state.status_notice = Some("Agent mode: Mission Plan (Offline)".into());
        }
        "/chat" => {
            state.agent_mode = AgentRunMode::Chat;
            state.status_notice = Some("Agent mode: Chat".into());
        }
        "/tools" => {
            state.agent_mode = AgentRunMode::ToolLoop;
            state.status_notice = Some("Agent mode: Tool Loop".into());
        }
        "/clear" => {
            state.create_new_session();
            state.status_notice = Some("Started new conversation".into());
        }
        "/test" => {
            state.layout.terminal_open = true;
            state.mark_layout_dirty();
            if !state.terminal_busy {
                state.terminal_history.push("cargo test --workspace".into());
                state.terminal_busy = true;
                commands.push(UiCommand::RunTerminalCommand {
                    workspace_root: state.workspace_root.clone(),
                    trusted: state.workspace_trusted,
                    command_line: "cargo test --workspace".into(),
                });
            }
        }
        "/status" => {
            state.layout.terminal_open = true;
            state.mark_layout_dirty();
            if !state.terminal_busy {
                state.terminal_history.push("git status -sb".into());
                state.terminal_busy = true;
                commands.push(UiCommand::RunTerminalCommand {
                    workspace_root: state.workspace_root.clone(),
                    trusted: state.workspace_trusted,
                    command_line: "git status -sb".into(),
                });
            }
        }
        _ => {}
    }
}

fn render_file_dialog(ui: &mut egui::Ui, state: &mut AppState) {
    let Some(mut dialog) = state.file_dialog.take() else {
        return;
    };

    let title = match dialog.kind {
        FileDialogKind::OpenFile => "Open File",
        FileDialogKind::SaveAs { .. } => "Save File As",
        FileDialogKind::OpenFolder => "Open Workspace Folder",
    };

    let mut keep_open = true;
    let mut confirm_action = false;

    egui::Window::new(title)
        .collapsible(false)
        .resizable(true)
        .default_size([540.0, 380.0])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.small_button("Up").clicked() {
                    if let Some(parent) = dialog.current_dir.parent() {
                        dialog.current_dir = parent.to_path_buf();
                        dialog.path_input = dialog.current_dir.to_string_lossy().to_string();
                        dialog.refresh_entries();
                    }
                }
                if ui.small_button("Workspace").clicked() {
                    dialog.current_dir = state.workspace_root.clone();
                    dialog.path_input = dialog.current_dir.to_string_lossy().to_string();
                    dialog.refresh_entries();
                }
                let path_resp = ui.add(
                    TextEdit::singleline(&mut dialog.path_input)
                        .desired_width((ui.available_width() - 60.0).max(160.0)),
                );
                let go = ui.small_button("Go").clicked()
                    || (path_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                if go {
                    let target = resolve_user_path(&state.workspace_root, &dialog.path_input);
                    if target.is_dir() {
                        dialog.current_dir = target;
                        dialog.path_input = dialog.current_dir.to_string_lossy().to_string();
                        dialog.refresh_entries();
                    } else if dialog.kind == FileDialogKind::OpenFile && target.is_file() {
                        if let Some(parent) = target.parent() {
                            dialog.current_dir = parent.to_path_buf();
                        }
                        if let Some(name) = target.file_name() {
                            dialog.filename_input = name.to_string_lossy().to_string();
                        }
                        confirm_action = true;
                    } else {
                        dialog.error = Some(format!("Path not found: {}", target.display()));
                    }
                }
            });

            if ui
                .checkbox(&mut dialog.show_hidden, "Show hidden files")
                .changed()
            {
                dialog.refresh_entries();
            }

            if let Some(err) = &dialog.error {
                ui.label(
                    RichText::new(err)
                        .small()
                        .color(Color32::from_rgb(248, 113, 113)),
                );
            }

            ui.separator();

            let mut navigate_dir = None;
            let mut clicked_file = None;
            ScrollArea::vertical()
                .id_salt("hostcode_file_dialog_list")
                .max_height(220.0)
                .show(ui, |ui| {
                    for entry in &dialog.entries {
                        let label = if entry.is_dir {
                            format!("[DIR] {}", entry.name)
                        } else {
                            entry.name.clone()
                        };
                        if ui.selectable_label(false, label).clicked() {
                            if entry.is_dir {
                                navigate_dir = Some(entry.path.clone());
                            } else {
                                clicked_file = Some(entry.name.clone());
                            }
                        }
                    }
                });

            if let Some(dir) = navigate_dir {
                dialog.current_dir = dir;
                dialog.path_input = dialog.current_dir.to_string_lossy().to_string();
                dialog.refresh_entries();
            }
            if let Some(name) = clicked_file {
                dialog.filename_input = name;
            }

            ui.separator();

            if dialog.kind != FileDialogKind::OpenFolder {
                ui.horizontal(|ui| {
                    ui.label("File name:");
                    let fname_resp = ui.add(
                        TextEdit::singleline(&mut dialog.filename_input)
                            .desired_width(f32::INFINITY)
                            .hint_text("e.g. src/main.rs"),
                    );
                    if fname_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        confirm_action = true;
                    }
                });
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let primary_label = match dialog.kind {
                    FileDialogKind::OpenFile => "Open",
                    FileDialogKind::SaveAs { .. } => "Save",
                    FileDialogKind::OpenFolder => "Select Folder",
                };
                if ui.button(primary_label).clicked() {
                    confirm_action = true;
                }
                if ui.button("Cancel").clicked() {
                    keep_open = false;
                }
            });
        });

    if confirm_action {
        let outcome = match dialog.kind {
            FileDialogKind::OpenFolder => state.set_workspace_root(dialog.current_dir.clone()),
            FileDialogKind::OpenFile => {
                let target = if dialog.filename_input.trim().is_empty() {
                    resolve_user_path(&state.workspace_root, &dialog.path_input)
                } else {
                    resolve_user_path(&dialog.current_dir, &dialog.filename_input)
                };
                state.open_file_from_disk(&target).map(|_| ())
            }
            FileDialogKind::SaveAs { tab_index } => {
                if dialog.filename_input.trim().is_empty() {
                    Err("Enter a filename to save".into())
                } else {
                    let target = resolve_user_path(&dialog.current_dir, &dialog.filename_input);
                    state.save_tab_to_path(tab_index, &target)
                }
            }
        };

        match outcome {
            Ok(()) => keep_open = false,
            Err(err) => dialog.error = Some(err),
        }
    }

    if keep_open {
        state.file_dialog = Some(dialog);
    }
}

fn render_close_confirm_dialog(ui: &mut egui::Ui, state: &mut AppState) {
    let Some(idx) = state.pending_close_tab else {
        return;
    };
    let Some(tab_title) = state.tabs.get(idx).map(|t| t.title.clone()) else {
        state.pending_close_tab = None;
        return;
    };

    let mut action: Option<&'static str> = None;
    egui::Window::new("Unsaved Changes")
        .collapsible(false)
        .resizable(false)
        .show(ui, |ui| {
            ui.label(format!(
                "'{}' has unsaved edits. Save before closing?",
                tab_title
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Save & Close").clicked() {
                    action = Some("save");
                }
                if ui.button("Discard & Close").clicked() {
                    action = Some("discard");
                }
                if ui.button("Cancel").clicked() {
                    action = Some("cancel");
                }
            });
        });

    match action {
        Some("save") => {
            state.active_tab_index = idx;
            match state.save_active_tab() {
                Ok(true) => {
                    state.force_close_tab(idx);
                }
                Ok(false) => {
                    // Save As dialog opened; keep tab until saved.
                    state.pending_close_tab = None;
                }
                Err(_) => {
                    state.pending_close_tab = None;
                }
            }
        }
        Some("discard") => state.force_close_tab(idx),
        Some("cancel") => state.pending_close_tab = None,
        _ => {}
    }
}
