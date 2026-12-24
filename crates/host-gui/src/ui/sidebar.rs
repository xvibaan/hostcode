use egui::{Frame, Margin, RichText, Rounding, ScrollArea, Stroke};

use crate::platform;
use crate::state::{AppState, SidebarTab, WorkspaceMode};
use crate::ui::theme;

pub fn render(ctx: &egui::Context, state: &mut AppState) {
    let cmd_key = platform::cmd_key_label();

    egui::SidePanel::left("hostcode_sidebar")
        .resizable(true)
        .default_width(264.0)
        .width_range(195.0..=380.0)
        .frame(
            Frame::none()
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .inner_margin(Margin::same(12.0)),
        )
        .show(ctx, |ui| {
            let prev_tab = state.layout.sidebar_tab;
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut state.layout.sidebar_tab, SidebarTab::Files, "Files");
                ui.selectable_value(
                    &mut state.layout.sidebar_tab,
                    SidebarTab::Sessions,
                    "Sessions",
                );
                ui.selectable_value(&mut state.layout.sidebar_tab, SidebarTab::Agents, "Agents");
                ui.selectable_value(
                    &mut state.layout.sidebar_tab,
                    SidebarTab::Downloads,
                    "Downloads",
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
                    SidebarTab::Files => render_files_tab(ui, state, cmd_key),
                    SidebarTab::Sessions => render_sessions_tab(ui, state),
                    SidebarTab::Agents => render_agents_tab(ui, state),
                    SidebarTab::Downloads => render_downloads_tab(ui, state),
                    SidebarTab::Capabilities => render_slots_tab(ui, state),
                });
        });
}

fn render_files_tab(ui: &mut egui::Ui, state: &mut AppState, cmd_key: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("OPEN BUFFERS")
                .small()
                .color(theme::TEXT_MUTED),
        );
        if ui
            .small_button("+ New")
            .on_hover_text(format!("New tab ({}+N)", cmd_key))
            .clicked()
        {
            state.open_new_tab();
        }
        if ui
            .small_button("Open")
            .on_hover_text(format!("Open file ({}+O)", cmd_key))
            .clicked()
        {
            state.open_file_dialog();
        }
    });
    ui.add_space(4.0);

    let mut selected_idx = None;
    for (idx, tab) in state.tabs.iter().enumerate() {
        let is_active = idx == state.active_tab_index;
        let disp = tab.display_path(&state.workspace_root);
        let label = if tab.dirty {
            format!("{} *", disp)
        } else {
            disp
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
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        ui.label(RichText::new("WORKSPACE").small().color(theme::TEXT_MUTED));
        if ui.small_button("Folder...").clicked() {
            state.open_folder_dialog();
        }
        if ui.small_button("Refresh").clicked() {
            state.refresh_explorer();
        }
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
        let name = entry.rel_path.rsplit('/').next().unwrap_or(&entry.rel_path);
        if entry.is_dir {
            ui.label(
                RichText::new(format!("{}{}/", indent, name))
                    .small()
                    .color(theme::TEXT_MUTED),
            );
        } else if ui
            .selectable_label(false, format!("{}{}", indent, name))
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

fn render_sessions_tab(ui: &mut egui::Ui, state: &mut AppState) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("AGENT SESSIONS")
                .small()
                .color(theme::TEXT_MUTED),
        );
        if ui.small_button("+ New").clicked() {
            state.create_new_session();
        }
    });
    ui.add_space(6.0);
    for (idx, session) in state.sessions.iter().enumerate() {
        let is_active = idx == state.active_session_index;
        let label = format!("{} ({})", session.title, session.messages.len());
        if ui.selectable_label(is_active, label).clicked() {
            state.active_session_index = idx;
            state.sessions_dirty = true;
        }
    }
}

fn render_agents_tab(ui: &mut egui::Ui, state: &mut AppState) {
    ui.label(
        RichText::new("AGENTS OVERVIEW")
            .small()
            .color(theme::TEXT_MUTED),
    );
    ui.add_space(6.0);
    let (q, r, d, b) = state.control.manager.counts();
    ui.label(RichText::new(format!("Teams: {}", state.control.manager.teams().len())).small());
    ui.label(
        RichText::new(format!("Missions: {}Q / {}R / {}D / {}B", q, r, d, b))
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
    ui.add_space(6.0);
    if ui.button("Open Agents Center").clicked() {
        state.layout.workspace_mode = WorkspaceMode::Agents;
        state.mark_layout_dirty();
    }
}

fn render_downloads_tab(ui: &mut egui::Ui, state: &mut AppState) {
    ui.label(RichText::new("DOWNLOADS").small().color(theme::TEXT_MUTED));
    ui.add_space(6.0);
    ui.label(
        RichText::new(format!(
            "Active transfers: {}",
            state.active_downloads_count()
        ))
        .small(),
    );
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
    ui.add_space(6.0);
    if ui.button("Open Downloads Hub").clicked() {
        state.layout.workspace_mode = WorkspaceMode::Downloads;
        state.mark_layout_dirty();
    }
}

fn render_slots_tab(ui: &mut egui::Ui, state: &mut AppState) {
    ui.label(
        RichText::new("EXTENSION SLOTS")
            .small()
            .color(theme::TEXT_MUTED),
    );
    ui.add_space(6.0);

    Frame::none()
        .fill(theme::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::same(8.0))
        .show(ui, |ui| {
            ui.label(RichText::new("Desktop Control").strong());
            ui.label(
                RichText::new(format!(
                    "Status: {} (Reserved / Off)",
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
