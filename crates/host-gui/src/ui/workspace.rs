use egui::{Color32, Frame, Key, Margin, RichText, Rounding, ScrollArea, Stroke, TextEdit};

use crate::editor_io::resolve_user_path;
use crate::platform;
use crate::runtime::{AgentRunMode, UiCommand};
use crate::state::{AppState, ChatMessage, FileDialogKind, WorkspaceMode};
use crate::ui::{agents_panel, downloads_panel, research_panel, theme};

pub fn render(ctx: &egui::Context, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    egui::CentralPanel::default()
        .frame(
            Frame::none()
                .fill(theme::BG_CANVAS)
                .inner_margin(Margin::same(14.0)),
        )
        .show(ctx, |ui| match state.layout.workspace_mode {
            WorkspaceMode::EditorOnly => render_editor_pane(ui, state),
            WorkspaceMode::AgentOnly => render_agent_pane(ui, state, commands),
            WorkspaceMode::Agents => agents_panel::render(ui, state, commands),
            WorkspaceMode::Downloads => downloads_panel::render(ui, state, commands),
            WorkspaceMode::Research => research_panel::render(ui, state, commands),
            WorkspaceMode::Split => {
                egui::SidePanel::right("hostcode_agent_split")
                    .resizable(true)
                    .default_width(410.0)
                    .width_range(300.0..=680.0)
                    .frame(
                        Frame::none()
                            .fill(theme::BG_PANEL)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::same(14.0)),
                    )
                    .show_inside(ui, |ui| {
                        render_agent_pane(ui, state, commands);
                    });

                egui::CentralPanel::default()
                    .frame(
                        Frame::none()
                            .fill(theme::BG_PANEL)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::same(14.0)),
                    )
                    .show_inside(ui, |ui| {
                        render_editor_pane(ui, state);
                    });
            }
        });

    render_file_dialog(ctx, state);
    render_close_confirm_dialog(ctx, state);
}

fn render_editor_pane(ui: &mut egui::Ui, state: &mut AppState) {
    let cmd_key = platform::cmd_key_label();
    let mut tab_to_select: Option<usize> = None;
    let mut tab_to_close: Option<usize> = None;

    // Tab strip
    ui.horizontal_wrapped(|ui| {
        for (idx, tab) in state.tabs.iter().enumerate() {
            let is_active = idx == state.active_tab_index;
            let title = if tab.dirty {
                format!("{} *", tab.title)
            } else {
                tab.title.clone()
            };

            ui.group(|ui| {
                ui.horizontal(|ui| {
                    if ui.selectable_label(is_active, title).clicked() {
                        tab_to_select = Some(idx);
                    }
                    if ui.small_button("x").on_hover_text("Close tab").clicked() {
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

    // File actions toolbar
    ui.horizontal(|ui| {
        if ui
            .small_button("Open...")
            .on_hover_text(format!("Open file from disk ({}+O)", cmd_key))
            .clicked()
        {
            state.open_file_dialog();
        }
        let has_tab = state.active_tab().is_some();
        if ui
            .add_enabled(has_tab, egui::Button::new("Save").small())
            .on_hover_text(format!("Save to disk ({}+S)", cmd_key))
            .clicked()
        {
            let _ = state.save_active_tab();
        }
        if ui
            .add_enabled(has_tab, egui::Button::new("Save As...").small())
            .on_hover_text(format!("Save to a new path ({}+Shift+S)", cmd_key))
            .clicked()
        {
            let idx = state.active_tab_index;
            state.open_save_as_dialog(idx);
        }
        let has_disk_path = state.active_tab().and_then(|t| t.path.as_ref()).is_some();
        if ui
            .add_enabled(has_disk_path, egui::Button::new("Reload").small())
            .on_hover_text("Reload file from disk")
            .clicked()
        {
            if let Err(err) = state.reload_active_tab() {
                state.status_notice = Some(err);
            }
        }
    });

    ui.separator();

    let workspace_root = state.workspace_root.clone();
    if let Some(tab) = state.active_tab_mut() {
        let disp_path = tab.display_path(&workspace_root);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(disp_path)
                    .monospace()
                    .small()
                    .color(theme::TEXT_MUTED),
            );
            if tab.dirty {
                ui.label(
                    RichText::new("Modified (Unsaved)")
                        .small()
                        .color(theme::ACCENT_SECONDARY),
                );
            } else {
                ui.label(
                    RichText::new("Saved")
                        .small()
                        .color(Color32::from_rgb(74, 222, 128)),
                );
            }
        });

        if let Some(err) = &tab.last_error {
            ui.label(
                RichText::new(err)
                    .small()
                    .color(Color32::from_rgb(248, 113, 113)),
            );
        }

        ui.add_space(4.0);

        ScrollArea::vertical()
            .id_salt(("hostcode_editor_scroll", tab.id))
            .show(ui, |ui| {
                let response = ui.add(
                    TextEdit::multiline(&mut tab.content)
                        .code_editor()
                        .lock_focus(true)
                        .desired_rows(28)
                        .desired_width(f32::INFINITY),
                );
                if response.changed() {
                    tab.recompute_dirty();
                }
            });
    } else {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(RichText::new("No open tabs").color(theme::TEXT_MUTED));
            ui.horizontal(|ui| {
                if ui.button("Open File...").clicked() {
                    state.open_file_dialog();
                }
                if ui.button("Create New Tab").clicked() {
                    state.open_new_tab();
                }
            });
        });
    }
}

fn render_agent_pane(ui: &mut egui::Ui, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Agent").strong());
        if state.agent_busy {
            ui.label(
                RichText::new("Working...")
                    .small()
                    .color(theme::ACCENT_SECONDARY),
            );
            if ui.small_button("Cancel").clicked() {
                commands.push(UiCommand::CancelAgent);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Agents Hub").clicked() {
                state.layout.workspace_mode = WorkspaceMode::Agents;
                state.mark_layout_dirty();
            }
        });
    });

    // Mode + Provider controls
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("agent_mode_select")
            .selected_text(state.agent_mode.label())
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

        let selected_provider = state
            .custom_api_profiles
            .iter()
            .find(|profile| profile.id == state.agent_provider_id)
            .map(|profile| profile.name.as_str())
            .unwrap_or(&state.agent_provider_id);
        egui::ComboBox::from_id_salt("agent_provider_select")
            .selected_text(selected_provider)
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
                for profile in &state.custom_api_profiles {
                    let configured = std::env::var_os(&profile.secret_env).is_some();
                    let label = if configured {
                        format!("{} (ready)", profile.name)
                    } else {
                        format!("{} (no {})", profile.name, profile.secret_env)
                    };
                    if ui
                        .selectable_label(state.agent_provider_id == profile.id, label)
                        .clicked()
                    {
                        state.agent_provider_id = profile.id.clone();
                        state.agent_model = profile.model.clone();
                    }
                }
            });

        ui.add(
            TextEdit::singleline(&mut state.agent_model)
                .desired_width(135.0)
                .hint_text("model"),
        );
    });

    if state.agent_mode != AgentRunMode::Chat {
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut state.agent_allow_write, "Allow Write");
            ui.checkbox(&mut state.agent_allow_run, "Allow Run");
            if state.agent_mode == AgentRunMode::ToolLoop {
                ui.checkbox(&mut state.agent_approve_side_effects, "Auto-Approve Staged");
            }
        });
    }

    ui.separator();

    let composer_reserve = 56.0;
    let stream_height = (ui.available_height() - composer_reserve).max(110.0);

    ScrollArea::vertical()
        .id_salt("hostcode_agent_scroll")
        .max_height(stream_height)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            if let Some(session) = state.active_session() {
                for msg in &session.messages {
                    let role_color = match msg.role.as_str() {
                        "You" => theme::ACCENT_SECONDARY,
                        "Error" => Color32::from_rgb(248, 113, 113),
                        _ => theme::ACCENT_PRIMARY,
                    };

                    Frame::none()
                        .fill(theme::BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(Margin::same(14.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new(&msg.role).strong().small().color(role_color));
                            ui.add_space(2.0);
                            ui.label(&msg.content);
                            if !msg.events.is_empty() {
                                ui.add_space(4.0);
                                ui.collapsing(
                                    RichText::new(format!("Trace ({} events)", msg.events.len()))
                                        .small()
                                        .color(theme::TEXT_MUTED),
                                    |ui| {
                                        for ev in &msg.events {
                                            ui.label(
                                                RichText::new(ev)
                                                    .monospace()
                                                    .small()
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        }
                                    },
                                );
                            }
                        });
                    ui.add_space(6.0);
                }
            }
        });

    ui.separator();

    ui.horizontal(|ui| {
        let input_width = (ui.available_width() - 70.0).max(120.0);
        let input_resp = ui.add(
            TextEdit::singleline(&mut state.agent_input)
                .hint_text("Ask HostCode Agent or enter a mission goal...")
                .desired_width(input_width),
        );

        let enter_pressed = input_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let send_clicked = ui
            .add_enabled(!state.agent_busy, egui::Button::new("Send"))
            .clicked();

        if (enter_pressed || send_clicked)
            && !state.agent_busy
            && !state.agent_input.trim().is_empty()
        {
            let prompt = std::mem::take(&mut state.agent_input);
            let active_file_path = state
                .active_tab()
                .map(|t| t.display_path(&state.workspace_root));
            let active_file_content = state.active_tab().map(|t| t.content.clone());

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
                custom_api: state
                    .custom_api_profiles
                    .iter()
                    .find(|profile| profile.id == state.agent_provider_id)
                    .cloned(),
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
    });
}

fn render_file_dialog(ctx: &egui::Context, state: &mut AppState) {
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
        .default_width(540.0)
        .default_height(380.0)
        .show(ctx, |ui| {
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

fn render_close_confirm_dialog(ctx: &egui::Context, state: &mut AppState) {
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
        .show(ctx, |ui| {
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
