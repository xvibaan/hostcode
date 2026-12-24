//! Antigravity-style Command Palette (`Ctrl+K` / `Cmd+K`).
//!
//! Provides instant keyboard-first navigation across workspace modes,
//! conversations, open buffers, panels, and common commands.

use egui::{Align2, CornerRadius, Frame, Key, Margin, RichText, ScrollArea, Stroke, TextEdit};

use crate::runtime::UiCommand;
use crate::state::{AppState, OverviewTab, WorkspaceMode};
use crate::ui::theme;

#[derive(Clone)]
enum PaletteAction {
    NewConversation,
    NewTab,
    OpenFile,
    OpenFolder,
    ToggleSidebar,
    ToggleOverview,
    ToggleMaximizeOverview,
    ToggleTerminal,
    ToggleTrust,
    SetMode(WorkspaceMode),
    OpenOverviewTab(OverviewTab),
    SwitchSession(usize),
    SwitchTab(usize),
    RunTerminal(&'static str),
}

struct PaletteEntry {
    category: &'static str,
    title: String,
    subtitle: String,
    action: PaletteAction,
}

pub fn render(ui: &mut egui::Ui, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    if !state.command_palette_open {
        return;
    }

    let mut close = false;
    let mut chosen: Option<PaletteAction> = None;

    if ui.input(|i| i.key_pressed(Key::Escape)) {
        state.command_palette_open = false;
        return;
    }

    egui::Window::new("Command Palette")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, [0.0, 64.0])
        .fixed_size([520.0, 360.0])
        .frame(
            Frame::NONE
                .fill(theme::BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_ACCENT))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(14))
                .shadow(egui::Shadow {
                    offset: [0, 14],
                    blur: 36,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(190),
                }),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("◈")
                        .size(15.0)
                        .color(theme::ACCENT_PRIMARY),
                );
                let resp = ui.add(
                    TextEdit::singleline(&mut state.command_palette_query)
                        .hint_text("Type a command, switch mode, jump to thread or file...")
                        .frame(Frame::NONE)
                        .desired_width((ui.available_width() - 42.0).max(200.0)),
                );
                resp.request_focus();
                if ui.small_button("Esc").clicked() {
                    close = true;
                }
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);

            let entries = build_entries(state);
            let q = state.command_palette_query.trim().to_ascii_lowercase();
            let filtered: Vec<PaletteEntry> = entries
                .into_iter()
                .filter(|e| {
                    q.is_empty()
                        || e.title.to_ascii_lowercase().contains(&q)
                        || e.subtitle.to_ascii_lowercase().contains(&q)
                        || e.category.to_ascii_lowercase().contains(&q)
                })
                .collect();

            if ui.input(|i| i.key_pressed(Key::Enter)) {
                if let Some(first) = filtered.first() {
                    chosen = Some(first.action.clone());
                }
            }

            ScrollArea::vertical()
                .id_salt("hostcode_palette_scroll")
                .max_height(280.0)
                .show(ui, |ui| {
                    if filtered.is_empty() {
                        ui.label(
                            RichText::new("No matching commands.")
                                .small()
                                .color(theme::TEXT_MUTED),
                        );
                    }
                    for entry in &filtered {
                        let resp = Frame::NONE
                            .fill(theme::BG_PANEL)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(entry.category)
                                            .small()
                                            .strong()
                                            .color(theme::ACCENT_PRIMARY),
                                    );
                                    ui.label(
                                        RichText::new(&entry.title)
                                            .strong()
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(&entry.subtitle)
                                                    .small()
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        },
                                    );
                                });
                            })
                            .response
                            .interact(egui::Sense::click());

                        if resp.clicked() {
                            chosen = Some(entry.action.clone());
                        }
                        ui.add_space(4.0);
                    }
                });
        });

    if let Some(action) = chosen {
        execute_action(state, commands, action);
        close = true;
    }

    if close {
        state.command_palette_open = false;
        state.command_palette_query.clear();
    }
}

fn build_entries(state: &AppState) -> Vec<PaletteEntry> {
    let mut entries = vec![
        PaletteEntry {
            category: "THREAD",
            title: "New Conversation".into(),
            subtitle: "Start fresh agent thread".into(),
            action: PaletteAction::NewConversation,
        },
        PaletteEntry {
            category: "MODE",
            title: "Agent Canvas (Antigravity View)".into(),
            subtitle: "Focus conversation + Overview side panel".into(),
            action: PaletteAction::SetMode(WorkspaceMode::AgentOnly),
        },
        PaletteEntry {
            category: "MODE",
            title: "Split IDE View".into(),
            subtitle: "Code Editor + Agent Stream".into(),
            action: PaletteAction::SetMode(WorkspaceMode::Split),
        },
        PaletteEntry {
            category: "MODE",
            title: "Editor Only".into(),
            subtitle: "Distraction-free code editor".into(),
            action: PaletteAction::SetMode(WorkspaceMode::EditorOnly),
        },
        PaletteEntry {
            category: "MODE",
            title: "Swarm & Agents Hub".into(),
            subtitle: "Teams, Missions, Task Board, Doctor".into(),
            action: PaletteAction::SetMode(WorkspaceMode::Agents),
        },
        PaletteEntry {
            category: "MODE",
            title: "Browser / Research".into(),
            subtitle: "Read-only web search & page preview".into(),
            action: PaletteAction::SetMode(WorkspaceMode::Research),
        },
        PaletteEntry {
            category: "MODE",
            title: "Models & Downloads".into(),
            subtitle: "Local Ollama & model downloads".into(),
            action: PaletteAction::SetMode(WorkspaceMode::Downloads),
        },
        PaletteEntry {
            category: "PANEL",
            title: "Toggle Overview Side Panel".into(),
            subtitle: "Show / hide right auxiliary pane".into(),
            action: PaletteAction::ToggleOverview,
        },
        PaletteEntry {
            category: "PANEL",
            title: "Maximize / Restore Side Panel".into(),
            subtitle: "Wide view for Browser & Files".into(),
            action: PaletteAction::ToggleMaximizeOverview,
        },
        PaletteEntry {
            category: "PANEL",
            title: "Open Built-in Browser in Side Panel".into(),
            subtitle: "Overview → Browser tab".into(),
            action: PaletteAction::OpenOverviewTab(OverviewTab::Browser),
        },
        PaletteEntry {
            category: "PANEL",
            title: "Toggle Left Sidebar".into(),
            subtitle: "Threads & workspace explorer".into(),
            action: PaletteAction::ToggleSidebar,
        },
        PaletteEntry {
            category: "PANEL",
            title: "Toggle Bottom Terminal".into(),
            subtitle: "Trust-gated workspace terminal".into(),
            action: PaletteAction::ToggleTerminal,
        },
        PaletteEntry {
            category: "FILE",
            title: "New Untitled File Tab".into(),
            subtitle: "Open scratch buffer".into(),
            action: PaletteAction::NewTab,
        },
        PaletteEntry {
            category: "FILE",
            title: "Open File from Disk...".into(),
            subtitle: "File picker dialog".into(),
            action: PaletteAction::OpenFile,
        },
        PaletteEntry {
            category: "FILE",
            title: "Open Workspace Folder...".into(),
            subtitle: "Switch repository root".into(),
            action: PaletteAction::OpenFolder,
        },
        PaletteEntry {
            category: "TRUST",
            title: if state.workspace_trusted {
                "Revoke Workspace Trust".into()
            } else {
                "Grant Workspace Trust".into()
            },
            subtitle: "Fail-closed execution gate".into(),
            action: PaletteAction::ToggleTrust,
        },
        PaletteEntry {
            category: "RUN",
            title: "cargo check --workspace".into(),
            subtitle: "Run in integrated terminal".into(),
            action: PaletteAction::RunTerminal("cargo check --workspace"),
        },
        PaletteEntry {
            category: "RUN",
            title: "cargo test --workspace".into(),
            subtitle: "Run workspace test suite".into(),
            action: PaletteAction::RunTerminal("cargo test --workspace"),
        },
    ];

    for (idx, session) in state.sessions.iter().enumerate() {
        entries.push(PaletteEntry {
            category: "SESSION",
            title: session.title.clone(),
            subtitle: format!("{} messages", session.messages.len()),
            action: PaletteAction::SwitchSession(idx),
        });
    }

    for (idx, tab) in state.tabs.iter().enumerate() {
        entries.push(PaletteEntry {
            category: "TAB",
            title: tab.title.clone(),
            subtitle: tab.display_path(&state.workspace_root),
            action: PaletteAction::SwitchTab(idx),
        });
    }

    entries
}

fn execute_action(state: &mut AppState, commands: &mut Vec<UiCommand>, action: PaletteAction) {
    match action {
        PaletteAction::NewConversation => {
            state.create_new_session();
            if matches!(
                state.layout.workspace_mode,
                WorkspaceMode::EditorOnly | WorkspaceMode::Downloads | WorkspaceMode::Research
            ) {
                state.layout.workspace_mode = WorkspaceMode::AgentOnly;
                state.mark_layout_dirty();
            }
        }
        PaletteAction::NewTab => {
            state.open_new_tab();
            if state.layout.workspace_mode == WorkspaceMode::AgentOnly {
                state.layout.workspace_mode = WorkspaceMode::Split;
                state.mark_layout_dirty();
            }
        }
        PaletteAction::OpenFile => state.open_file_dialog(),
        PaletteAction::OpenFolder => state.open_folder_dialog(),
        PaletteAction::ToggleSidebar => {
            state.layout.sidebar_open = !state.layout.sidebar_open;
            state.mark_layout_dirty();
        }
        PaletteAction::ToggleOverview => {
            state.layout.overview_open = !state.layout.overview_open;
            state.mark_layout_dirty();
        }
        PaletteAction::ToggleMaximizeOverview => {
            state.layout.overview_open = true;
            state.layout.overview_maximized = !state.layout.overview_maximized;
            state.mark_layout_dirty();
        }
        PaletteAction::ToggleTerminal => {
            state.layout.terminal_open = !state.layout.terminal_open;
            state.mark_layout_dirty();
        }
        PaletteAction::ToggleTrust => {
            state.workspace_trusted = !state.workspace_trusted;
            state.status_notice = Some(if state.workspace_trusted {
                "Workspace trust granted".into()
            } else {
                "Workspace trust revoked (fail-closed)".into()
            });
        }
        PaletteAction::SetMode(mode) => {
            state.layout.workspace_mode = mode;
            state.mark_layout_dirty();
        }
        PaletteAction::OpenOverviewTab(tab) => {
            state.layout.overview_open = true;
            state.layout.overview_tab = tab;
            state.mark_layout_dirty();
        }
        PaletteAction::SwitchSession(idx) => {
            if idx < state.sessions.len() {
                state.active_session_index = idx;
                state.sessions_dirty = true;
            }
        }
        PaletteAction::SwitchTab(idx) => {
            if idx < state.tabs.len() {
                state.active_tab_index = idx;
                if state.layout.workspace_mode == WorkspaceMode::AgentOnly {
                    state.layout.workspace_mode = WorkspaceMode::Split;
                    state.mark_layout_dirty();
                }
            }
        }
        PaletteAction::RunTerminal(cmd) => {
            state.layout.terminal_open = true;
            state.mark_layout_dirty();
            if !state.terminal_busy {
                state.terminal_history.push(cmd.to_string());
                state.terminal_busy = true;
                commands.push(UiCommand::RunTerminalCommand {
                    workspace_root: state.workspace_root.clone(),
                    trusted: state.workspace_trusted,
                    command_line: cmd.to_string(),
                });
            }
        }
    }
}
