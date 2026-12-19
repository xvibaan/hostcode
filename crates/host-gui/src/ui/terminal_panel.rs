//! Trust-gated integrated Terminal panel backed by `host_core::terminal::run_in_workspace`.
//!
//! Runs commands asynchronously on the Tokio runtime with no shell interpolation,
//! output capped at `MAX_OUTPUT_BYTES`, and automatic secret redaction.

use egui::{Color32, Frame, Key, Margin, RichText, Rounding, ScrollArea, Stroke, TextEdit};

use crate::runtime::UiCommand;
use crate::state::AppState;
use crate::ui::theme;

pub fn render(ctx: &egui::Context, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    egui::TopBottomPanel::bottom("hostcode_terminal_panel")
        .resizable(true)
        .default_height(200.0)
        .height_range(110.0..=420.0)
        .frame(
            Frame::none()
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .inner_margin(Margin::same(8.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Terminal").strong());
                ui.label(
                    RichText::new(format!("cwd: {}", state.workspace_root.display()))
                        .monospace()
                        .small()
                        .color(theme::TEXT_MUTED),
                );
                if state.terminal_busy {
                    ui.label(
                        RichText::new("Running...")
                            .small()
                            .color(theme::ACCENT_SECONDARY),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Close").clicked() {
                        state.layout.terminal_open = false;
                        state.mark_layout_dirty();
                    }
                    if ui.small_button("Clear").clicked() {
                        state.terminal_entries.clear();
                    }
                    if !state.terminal_busy {
                        if ui.small_button("cargo test").clicked() {
                            dispatch_terminal_cmd(state, commands, "cargo test --workspace".into());
                        }
                        if ui.small_button("cargo check").clicked() {
                            dispatch_terminal_cmd(
                                state,
                                commands,
                                "cargo check --workspace".into(),
                            );
                        }
                        if ui.small_button("git status").clicked() {
                            dispatch_terminal_cmd(state, commands, "git status -sb".into());
                        }
                    }
                });
            });

            if !state.workspace_trusted {
                ui.add_space(4.0);
                Frame::none()
                    .fill(theme::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(250, 204, 21)))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(Margin::symmetric(8.0, 4.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Workspace is untrusted (fail-closed): terminal commands are blocked.")
                                    .small()
                                    .color(Color32::from_rgb(250, 204, 21)),
                            );
                            if ui.small_button("Trust Workspace").clicked() {
                                state.workspace_trusted = true;
                                state.status_notice = Some("Workspace trust granted".into());
                            }
                        });
                    });
            }

            ui.separator();

            let input_reserve = 32.0;
            let log_height = (ui.available_height() - input_reserve).max(48.0);
            ScrollArea::vertical()
                .id_salt("hostcode_terminal_scroll")
                .max_height(log_height)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    if state.terminal_entries.is_empty() {
                        ui.label(
                            RichText::new("Enter a command (no shell interpolation; arguments tokenized safely; secrets redacted).")
                                .monospace()
                                .small()
                                .color(theme::TEXT_MUTED),
                        );
                    }
                    for entry in &state.terminal_entries {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("$ {}", entry.command_line))
                                    .monospace()
                                    .strong()
                                    .color(theme::ACCENT_PRIMARY),
                            );
                            if let Some(code) = entry.status {
                                let c = if code == 0 {
                                    Color32::from_rgb(74, 222, 128)
                                } else {
                                    Color32::from_rgb(248, 113, 113)
                                };
                                ui.label(
                                    RichText::new(format!("[exit {}]", code))
                                        .monospace()
                                        .small()
                                        .color(c),
                                );
                            }
                            if entry.truncated {
                                ui.label(
                                    RichText::new("[output truncated at 64 KiB]")
                                        .small()
                                        .color(Color32::from_rgb(250, 204, 21)),
                                );
                            }
                        });
                        if let Some(err) = &entry.error {
                            ui.label(
                                RichText::new(err)
                                    .monospace()
                                    .small()
                                    .color(Color32::from_rgb(248, 113, 113)),
                            );
                        }
                        if !entry.stdout.is_empty() {
                            ui.label(RichText::new(&entry.stdout).monospace().small());
                        }
                        if !entry.stderr.is_empty() {
                            ui.label(
                                RichText::new(&entry.stderr)
                                    .monospace()
                                    .small()
                                    .color(Color32::from_rgb(251, 146, 60)),
                            );
                        }
                        ui.add_space(4.0);
                    }
                });

            ui.horizontal(|ui| {
                ui.label(RichText::new("$").monospace().strong().color(theme::ACCENT_PRIMARY));
                let width = (ui.available_width() - 68.0).max(120.0);
                let resp = ui.add(
                    TextEdit::singleline(&mut state.terminal_input)
                        .font(egui::TextStyle::Monospace)
                        .hint_text("e.g. cargo check --workspace, git status, ls")
                        .desired_width(width),
                );

                // History navigation with Up/Down arrows while focused
                if resp.has_focus() {
                    if ui.input(|i| i.key_pressed(Key::ArrowUp)) && !state.terminal_history.is_empty()
                    {
                        let next_idx = match state.terminal_history_cursor {
                            None => state.terminal_history.len() - 1,
                            Some(0) => 0,
                            Some(i) => i - 1,
                        };
                        state.terminal_history_cursor = Some(next_idx);
                        state.terminal_input = state.terminal_history[next_idx].clone();
                    }
                    if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                        if let Some(cur) = state.terminal_history_cursor {
                            if cur + 1 < state.terminal_history.len() {
                                let next_idx = cur + 1;
                                state.terminal_history_cursor = Some(next_idx);
                                state.terminal_input = state.terminal_history[next_idx].clone();
                            } else {
                                state.terminal_history_cursor = None;
                                state.terminal_input.clear();
                            }
                        }
                    }
                }

                let enter_pressed = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let run_clicked = ui
                    .add_enabled(!state.terminal_busy, egui::Button::new("Run"))
                    .clicked();

                if (enter_pressed || run_clicked)
                    && !state.terminal_busy
                    && !state.terminal_input.trim().is_empty()
                {
                    let cmd = std::mem::take(&mut state.terminal_input);
                    dispatch_terminal_cmd(state, commands, cmd);
                }
            });
        });
}

fn dispatch_terminal_cmd(state: &mut AppState, commands: &mut Vec<UiCommand>, cmd: String) {
    let trimmed = cmd.trim().to_string();
    if trimmed.is_empty() {
        return;
    }
    state.terminal_history.push(trimmed.clone());
    state.terminal_history_cursor = None;
    state.terminal_busy = true;
    commands.push(UiCommand::RunTerminalCommand {
        workspace_root: state.workspace_root.clone(),
        trusted: state.workspace_trusted,
        command_line: trimmed,
    });
}
