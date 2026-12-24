use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Stroke, TextEdit};

use crate::platform;
use crate::state::{AppState, SidebarTab, WorkspaceMode};
use crate::ui::theme;

pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    let cmd_key = platform::cmd_key_label();

    egui::Panel::left("hostcode_sidebar")
        .resizable(true)
        .default_size(258.0)
        .size_range(210.0..=360.0)
        .frame(
            Frame::NONE
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .inner_margin(Margin::same(12)),
        )
        .show(ui, |ui| {
            // Antigravity Primary Top Anchor: "+ New Conversation"
            let new_chat_btn = egui::Button::new(
                RichText::new("+  New Conversation")
                    .strong()
                    .color(theme::BG_CANVAS),
            )
            .fill(theme::ACCENT_PRIMARY)
            .corner_radius(CornerRadius::same(9))
            .min_size(egui::vec2(ui.available_width(), 32.0));
            if ui.add(new_chat_btn).clicked() {
                state.create_new_session();
                state.layout.sidebar_tab = SidebarTab::Sessions;
                if matches!(
                    state.layout.workspace_mode,
                    WorkspaceMode::EditorOnly | WorkspaceMode::Downloads | WorkspaceMode::Research
                ) {
                    state.layout.workspace_mode = WorkspaceMode::AgentOnly;
                }
                state.mark_layout_dirty();
            }

            ui.add_space(10.0);

            // Compact Navigation Pill Strip
            let prev_tab = state.layout.sidebar_tab;
            Frame::NONE
                .fill(theme::BG_CANVAS)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(3))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                        ui.selectable_value(
                            &mut state.layout.sidebar_tab,
                            SidebarTab::Sessions,
                            "Threads",
                        );
                        ui.selectable_value(
                            &mut state.layout.sidebar_tab,
                            SidebarTab::Files,
                            "Files",
                        );
                        ui.selectable_value(
                            &mut state.layout.sidebar_tab,
                            SidebarTab::Agents,
                            "Swarm",
                        );
                        ui.selectable_value(
                            &mut state.layout.sidebar_tab,
                            SidebarTab::Downloads,
                            "Models",
                        );
                        ui.selectable_value(
                            &mut state.layout.sidebar_tab,
                            SidebarTab::Capabilities,
                            "Slots",
                        );
                    });
                });
            if state.layout.sidebar_tab != prev_tab {
                state.mark_layout_dirty();
            }

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);

            let footer_reserve = 46.0;
            let scroll_height = (ui.available_height() - footer_reserve).max(120.0);

            ScrollArea::vertical()
                .id_salt("hostcode_sidebar_scroll")
                .max_height(scroll_height)
                .show(ui, |ui| match state.layout.sidebar_tab {
                    SidebarTab::Files => render_files_tab(ui, state, cmd_key),
                    SidebarTab::Sessions => render_sessions_tab(ui, state),
                    SidebarTab::Agents => render_agents_tab(ui, state),
                    SidebarTab::Downloads => render_downloads_tab(ui, state),
                    SidebarTab::Capabilities => render_slots_tab(ui, state),
                });

            ui.add_space(6.0);
            // Pinned Workspace Footer Strip
            Frame::NONE
                .fill(theme::BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let dot_color = if state.workspace_trusted {
                            theme::SUCCESS
                        } else {
                            theme::WARNING
                        };
                        ui.label(RichText::new("●").small().color(dot_color));
                        ui.label(
                            RichText::new(&state.workspace_name)
                                .small()
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Folder").clicked() {
                                state.open_folder_dialog();
                            }
                        });
                    });
                });
        });
}

fn render_sessions_tab(ui: &mut egui::Ui, state: &mut AppState) {
    ui.add(
        TextEdit::singleline(&mut state.session_search_query)
            .hint_text("Search conversations...")
            .desired_width(f32::INFINITY),
    );
    ui.add_space(8.0);

    theme::section_kicker(ui, "CONVERSATIONS");
    ui.add_space(4.0);

    let filter = state.session_search_query.trim().to_ascii_lowercase();
    let mut selected_idx = None;

    for (idx, session) in state.sessions.iter().enumerate() {
        if !filter.is_empty() && !session.title.to_ascii_lowercase().contains(&filter) {
            continue;
        }
        let is_active = idx == state.active_session_index;
        let fill = if is_active {
            theme::BG_USER_BUBBLE
        } else {
            theme::BG_PANEL
        };
        let stroke = if is_active {
            Stroke::new(1.0_f32, theme::BORDER_ACCENT)
        } else {
            Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
        };

        let resp = Frame::NONE
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let dot = if is_active { "◈" } else { "○" };
                    let dot_color = if is_active {
                        theme::ACCENT_PRIMARY
                    } else {
                        theme::TEXT_MUTED
                    };
                    ui.label(RichText::new(dot).small().color(dot_color));
                    ui.label(
                        RichText::new(&session.title)
                            .strong()
                            .color(if is_active {
                                theme::TEXT_PRIMARY
                            } else {
                                theme::TEXT_SECONDARY
                            }),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}", session.messages.len()))
                                .small()
                                .color(theme::TEXT_MUTED),
                        );
                    });
                });
                if session.last_checkpoint.is_some() {
                    ui.label(
                        RichText::new("Checkpoint saved")
                            .small()
                            .color(theme::SUCCESS),
                    );
                }
            })
            .response
            .interact(egui::Sense::click());

        if resp.clicked() {
            selected_idx = Some(idx);
        }
        ui.add_space(4.0);
    }

    if let Some(idx) = selected_idx {
        state.active_session_index = idx;
        state.sessions_dirty = true;
    }
}

fn render_files_tab(ui: &mut egui::Ui, state: &mut AppState, cmd_key: &str) {
    ui.horizontal(|ui| {
        theme::section_kicker(ui, "OPEN BUFFERS");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .small_button("Open")
                .on_hover_text(format!("Open file ({}+O)", cmd_key))
                .clicked()
            {
                state.open_file_dialog();
            }
            if ui
                .small_button("+ New")
                .on_hover_text(format!("New tab ({}+N)", cmd_key))
                .clicked()
            {
                state.open_new_tab();
            }
        });
    });
    ui.add_space(4.0);

    let mut selected_idx = None;
    for (idx, tab) in state.tabs.iter().enumerate() {
        let is_active = idx == state.active_tab_index;
        let disp = tab.display_path(&state.workspace_root);
        let label = if tab.dirty {
            format!("● {}", disp)
        } else {
            format!("  {}", disp)
        };
        if ui.selectable_label(is_active, label).clicked() {
            selected_idx = Some(idx);
        }
    }
    if let Some(idx) = selected_idx {
        state.active_tab_index = idx;
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        theme::section_kicker(ui, "WORKSPACE");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button("Refresh").clicked() {
                state.refresh_explorer();
            }
            if ui.small_button("Folder...").clicked() {
                state.open_folder_dialog();
            }
        });
    });
    ui.label(
        RichText::new(state.workspace_root.display().to_string())
            .monospace()
            .small()
            .color(theme::TEXT_MUTED),
    );
    ui.add_space(4.0);

    let mut open_rel: Option<String> = None;
    for entry in &state.explorer_entries {
        let indent = "  ".repeat(entry.depth);
        let name = entry
            .rel_path
            .rsplit('/')
            .next()
            .unwrap_or(&entry.rel_path);
        if entry.is_dir {
            ui.label(
                RichText::new(format!("{}▸ {}/", indent, name))
                    .small()
                    .color(theme::TEXT_MUTED),
            );
        } else if ui
            .selectable_label(false, format!("{}  {}", indent, name))
            .clicked()
        {
            open_rel = Some(entry.rel_path.clone());
        }
    }

    if let Some(rel) = open_rel {
        let full_path = state.workspace_root.join(rel);
        if let Err(err) = state.open_file_from_disk(&full_path) {
            state.status_notice = Some(err);
        } else if matches!(
            state.layout.workspace_mode,
            WorkspaceMode::AgentOnly | WorkspaceMode::Agents | WorkspaceMode::Downloads
        ) {
            state.layout.workspace_mode = WorkspaceMode::Split;
            state.mark_layout_dirty();
        }
    }
}

fn render_agents_tab(ui: &mut egui::Ui, state: &mut AppState) {
    theme::section_kicker(ui, "SWARM OVERVIEW");
    ui.add_space(6.0);
    let (q, r, d, b) = state.control.manager.counts();
    theme::card_frame().show(ui, |ui| {
        ui.label(
            RichText::new(format!("Teams: {}", state.control.manager.teams().len()))
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("Missions: {}Q · {}R · {}D · {}B", q, r, d, b))
                .small()
                .color(theme::TEXT_MUTED),
        );
        ui.label(
            RichText::new(format!("Open tasks: {}", state.control.board.open_count()))
                .small()
                .color(theme::TEXT_MUTED),
        );
        ui.label(
            RichText::new(format!("Memory notes: {}", state.memory.len()))
                .small()
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(8.0);
        if ui.button("Open Swarm Hub →").clicked() {
            state.layout.workspace_mode = WorkspaceMode::Agents;
            state.mark_layout_dirty();
        }
    });
}

fn render_downloads_tab(ui: &mut egui::Ui, state: &mut AppState) {
    theme::section_kicker(ui, "LOCAL MODELS & DOWNLOADS");
    ui.add_space(6.0);
    theme::card_frame().show(ui, |ui| {
        ui.label(
            RichText::new(format!(
                "Active transfers: {}",
                state.active_downloads_count()
            ))
            .strong()
            .color(theme::TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("Saved files: {}", state.downloaded_files.len()))
                .small()
                .color(theme::TEXT_MUTED),
        );
        ui.label(
            RichText::new(format!("Ollama models: {}", state.ollama_models.len()))
                .small()
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(8.0);
        if ui.button("Open Models Hub →").clicked() {
            state.layout.workspace_mode = WorkspaceMode::Downloads;
            state.mark_layout_dirty();
        }
    });
}

fn render_slots_tab(ui: &mut egui::Ui, state: &mut AppState) {
    theme::section_kicker(ui, "EXTENSION SLOTS");
    ui.add_space(6.0);

    theme::card_frame().show(ui, |ui| {
        ui.label(RichText::new("Desktop Control").strong());
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!(
                "Status: {} (Reserved / Off)",
                state.desktop_control.status_label
            ))
            .small()
            .color(theme::TEXT_MUTED),
        );
        ui.add_space(6.0);
        if ui.small_button("Inspect Slot").clicked() {
            state.layout.desktop_drawer_open = true;
            state.mark_layout_dirty();
        }
    });
}
