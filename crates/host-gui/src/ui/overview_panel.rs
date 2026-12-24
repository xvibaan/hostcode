//! Antigravity-style right-hand Overview & Auxiliary Side Panel.
//!
//! Houses quick launchers, live Swarm/Missions status, active context &
//! checkpoint artifacts, quick file switcher, embedded browser research, and
//! terminal output without leaving the main conversation stream.

use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Stroke};

use crate::platform;
use crate::runtime::UiCommand;
use crate::state::{AppState, OverviewTab, WorkspaceMode};
use crate::ui::{research_panel, theme};

pub fn render(ui: &mut egui::Ui, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    let cmd_key = platform::cmd_key_label();
    let max_width = (ui.available_width() * 0.82).max(420.0);
    let default_width = if state.layout.overview_maximized {
        max_width
    } else {
        340.0
    };

    egui::Panel::right("hostcode_antigravity_overview")
        .resizable(true)
        .default_size(default_width)
        .size_range(280.0..=max_width)
        .frame(
            Frame::NONE
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .inner_margin(Margin::same(12)),
        )
        .show(ui, |ui| {
            // Header bar with tab pills + maximize / close controls
            ui.horizontal(|ui| {
                let prev = state.layout.overview_tab;
                ui.selectable_value(
                    &mut state.layout.overview_tab,
                    OverviewTab::Overview,
                    "Overview",
                );
                ui.selectable_value(&mut state.layout.overview_tab, OverviewTab::Files, "Files");
                ui.selectable_value(
                    &mut state.layout.overview_tab,
                    OverviewTab::Browser,
                    "Browser",
                );
                ui.selectable_value(
                    &mut state.layout.overview_tab,
                    OverviewTab::Terminal,
                    "Terminal",
                );
                if state.layout.overview_tab != prev {
                    state.mark_layout_dirty();
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button("×")
                        .on_hover_text(format!("Close side panel ({}+Shift+O)", cmd_key))
                        .clicked()
                    {
                        state.layout.overview_open = false;
                        state.layout.overview_maximized = false;
                        state.mark_layout_dirty();
                    }
                    let max_icon = if state.layout.overview_maximized {
                        "◫"
                    } else {
                        "⛶"
                    };
                    if ui
                        .small_button(max_icon)
                        .on_hover_text(format!("Toggle wide side panel ({}+Shift+M)", cmd_key))
                        .clicked()
                    {
                        state.layout.overview_maximized = !state.layout.overview_maximized;
                        state.mark_layout_dirty();
                    }
                });
            });

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(6.0);

            match state.layout.overview_tab {
                OverviewTab::Overview => render_overview_tab(ui, state, commands),
                OverviewTab::Files => render_files_quick_tab(ui, state),
                OverviewTab::Browser => {
                    research_panel::render(ui, state, commands);
                }
                OverviewTab::Terminal => render_terminal_quick_tab(ui, state, commands),
            }
        });
}

fn render_overview_tab(ui: &mut egui::Ui, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    ScrollArea::vertical()
        .id_salt("hostcode_overview_scroll")
        .show(ui, |ui| {
            // Quick launcher strip
            theme::section_kicker(ui, "QUICK LAUNCH");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Open Split IDE").clicked() {
                    state.layout.workspace_mode = WorkspaceMode::Split;
                    state.mark_layout_dirty();
                }
                if ui.small_button("Swarm Hub").clicked() {
                    state.layout.workspace_mode = WorkspaceMode::Agents;
                    state.mark_layout_dirty();
                }
                if ui.small_button("Models").clicked() {
                    state.layout.workspace_mode = WorkspaceMode::Downloads;
                    state.mark_layout_dirty();
                }
                if ui.small_button("Run Doctor").clicked() && !state.doctor_running {
                    state.doctor_running = true;
                    commands.push(UiCommand::RunDoctor {
                        workspace_root: state.workspace_root.clone(),
                        trusted: state.workspace_trusted,
                    });
                }
            });

            ui.add_space(10.0);

            // Active Context Card
            theme::card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::section_kicker(ui, "WORKSPACE CONTEXT");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if state.workspace_trusted {
                            theme::status_pill(ui, "● Trusted", theme::SUCCESS);
                        } else {
                            theme::status_pill(ui, "▲ Untrusted", theme::WARNING);
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(&state.workspace_name)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(state.workspace_root.display().to_string())
                        .monospace()
                        .small()
                        .color(theme::TEXT_MUTED),
                );
                if let Some(tab) = state.active_tab() {
                    ui.add_space(6.0);
                    let disp = tab.display_path(&state.workspace_root);
                    let lines = tab.content.lines().count();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Active file:").small().color(theme::TEXT_MUTED));
                        ui.label(
                            RichText::new(format!("{} ({}L)", disp, lines))
                                .monospace()
                                .small()
                                .color(theme::ACCENT_SECONDARY),
                        );
                    });
                }
            });

            ui.add_space(10.0);

            // Swarm & Tasks Live Snapshot
            theme::card_frame().show(ui, |ui| {
                let (q, r, d, b) = state.control.manager.counts();
                ui.horizontal(|ui| {
                    theme::section_kicker(ui, "SWARM & MISSIONS");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Manage →").clicked() {
                            state.layout.workspace_mode = WorkspaceMode::Agents;
                            state.mark_layout_dirty();
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    theme::status_pill(
                        ui,
                        &format!("{} Teams", state.control.manager.teams().len()),
                        theme::ACCENT_PRIMARY,
                    );
                    theme::status_pill(ui, &format!("{} Running", r), theme::ACCENT_SECONDARY);
                    theme::status_pill(ui, &format!("{} Done", d), theme::SUCCESS);
                    if b > 0 {
                        theme::status_pill(ui, &format!("{} Blocked", b), theme::DANGER);
                    }
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "Queued: {} · Open tasks: {} · Memory notes: {}",
                        q,
                        state.control.board.open_count(),
                        state.memory.len()
                    ))
                    .small()
                    .color(theme::TEXT_MUTED),
                );
            });

            ui.add_space(10.0);

            // Latest Checkpoint / Artifact Card
            theme::card_frame().show(ui, |ui| {
                theme::section_kicker(ui, "SESSION ARTIFACT / CHECKPOINT");
                ui.add_space(4.0);
                if let Some(checkpoint) = state
                    .active_session()
                    .and_then(|s| s.last_checkpoint.as_deref())
                {
                    let preview: String = checkpoint.chars().take(420).collect();
                    Frame::NONE
                        .fill(theme::BG_CANVAS)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(preview)
                                    .monospace()
                                    .small()
                                    .color(theme::TEXT_SECONDARY),
                            );
                        });
                } else {
                    ui.label(
                        RichText::new(
                            "No mission checkpoint yet. Run a Mission Plan or Tool Loop prompt to capture a structured artifact here.",
                        )
                        .small()
                        .color(theme::TEXT_MUTED),
                    );
                }
            });

            ui.add_space(10.0);

            // Local & Cloud Model Routing Snapshot
            theme::card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::section_kicker(ui, "MODEL ROUTING");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ollama_color = if state.ollama_reachable {
                            theme::SUCCESS
                        } else {
                            theme::TEXT_MUTED
                        };
                        let ollama_label = if state.ollama_reachable {
                            format!("Ollama ({})", state.ollama_models.len())
                        } else {
                            "Ollama offline".into()
                        };
                        theme::status_pill(ui, &ollama_label, ollama_color);
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "{} / {}",
                        state.agent_provider_id, state.agent_model
                    ))
                    .monospace()
                    .small()
                    .color(theme::TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(format!("Mode: {}", state.agent_mode.label()))
                        .small()
                        .color(theme::TEXT_MUTED),
                );
            });
        });
}

fn render_files_quick_tab(ui: &mut egui::Ui, state: &mut AppState) {
    ScrollArea::vertical()
        .id_salt("hostcode_overview_files_scroll")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                theme::section_kicker(ui, "OPEN TABS");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("+ New").clicked() {
                        state.open_new_tab();
                        state.layout.workspace_mode = WorkspaceMode::Split;
                        state.mark_layout_dirty();
                    }
                    if ui.small_button("Open...").clicked() {
                        state.open_file_dialog();
                    }
                });
            });
            ui.add_space(4.0);

            let mut select_idx = None;
            for (idx, tab) in state.tabs.iter().enumerate() {
                let active = idx == state.active_tab_index;
                let marker = if tab.dirty { "● " } else { "  " };
                let label = format!("{}{}", marker, tab.display_path(&state.workspace_root));
                if ui.selectable_label(active, label).clicked() {
                    select_idx = Some(idx);
                }
            }
            if let Some(idx) = select_idx {
                state.active_tab_index = idx;
                if state.layout.workspace_mode == WorkspaceMode::AgentOnly {
                    state.layout.workspace_mode = WorkspaceMode::Split;
                    state.mark_layout_dirty();
                }
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);

            theme::section_kicker(ui, "WORKSPACE FILES");
            ui.add_space(4.0);
            let mut open_rel: Option<String> = None;
            for entry in state.explorer_entries.iter().take(120) {
                let indent = "  ".repeat(entry.depth);
                let name = entry
                    .rel_path
                    .rsplit('/')
                    .next()
                    .unwrap_or(&entry.rel_path);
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
                } else {
                    state.layout.workspace_mode = WorkspaceMode::Split;
                    state.mark_layout_dirty();
                }
            }
        });
}

fn render_terminal_quick_tab(
    ui: &mut egui::Ui,
    state: &mut AppState,
    commands: &mut Vec<UiCommand>,
) {
    ui.horizontal_wrapped(|ui| {
        if !state.terminal_busy {
            for (label, cmd) in [
                ("git status", "git status -sb"),
                ("cargo check", "cargo check --workspace"),
                ("cargo test", "cargo test --workspace"),
            ] {
                if ui.small_button(label).clicked() {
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
        if ui.small_button("Dock Bottom").clicked() {
            state.layout.terminal_open = true;
            state.mark_layout_dirty();
        }
    });

    ui.add_space(6.0);
    if !state.workspace_trusted {
        theme::status_pill(ui, "Untrusted workspace — commands blocked", theme::WARNING);
        ui.add_space(6.0);
    }

    ScrollArea::vertical()
        .id_salt("hostcode_overview_term_scroll")
        .stick_to_bottom(true)
        .show(ui, |ui| {
            if state.terminal_entries.is_empty() {
                ui.label(
                    RichText::new("No terminal output yet.")
                        .small()
                        .color(theme::TEXT_MUTED),
                );
            }
            for entry in state.terminal_entries.iter().rev().take(12).rev() {
                theme::card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("$ {}", entry.command_line))
                                .monospace()
                                .small()
                                .strong()
                                .color(theme::ACCENT_PRIMARY),
                        );
                        if let Some(code) = entry.status {
                            let color = if code == 0 {
                                theme::SUCCESS
                            } else {
                                theme::DANGER
                            };
                            theme::status_pill(ui, &format!("exit {}", code), color);
                        }
                    });
                    if let Some(err) = &entry.error {
                        ui.label(RichText::new(err).monospace().small().color(theme::DANGER));
                    }
                    if !entry.stdout.is_empty() {
                        let preview: String = entry.stdout.chars().take(600).collect();
                        ui.label(RichText::new(preview).monospace().small());
                    }
                    if !entry.stderr.is_empty() {
                        let preview: String = entry.stderr.chars().take(400).collect();
                        ui.label(
                            RichText::new(preview)
                                .monospace()
                                .small()
                                .color(theme::WARNING),
                        );
                    }
                });
                ui.add_space(6.0);
            }
        });
}
