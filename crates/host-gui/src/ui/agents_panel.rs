//! Full Agents Hub UI backed directly by `host_ai_api`:
//! - Model slots & provider router (`ControlState`, `SlotKind`, fail-closed offline toggle)
//! - Manager & bounded parallel teams (`Manager`, `dashboard::summarize`)
//! - Verification-gated task board (`Board`, `TaskState`)
//! - Doctor preflight diagnostics (`Doctor`, `Health`)
//! - Secret-safe session memory (`Memory`)

use egui::{Color32, Frame, Margin, RichText, Rounding, ScrollArea, Stroke, TextEdit};
use host_ai_api::board::TaskState;
use host_ai_api::dashboard::summarize;
use host_ai_api::doctor::Health;
use host_ai_api::manager::MissionState;

use crate::runtime::UiCommand;
use crate::state::AppState;
use crate::ui::theme;

pub fn render(ui: &mut egui::Ui, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Agents Control Center").strong().size(15.0));
        ui.separator();

        let summary = summarize(
            &state.control.manager,
            &state.control.board,
            &state.control.doctor,
            state.control.approval_holds,
        );
        ui.label(
            RichText::new(summary.headline())
                .small()
                .color(theme::ACCENT_SECONDARY),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let doc_btn = ui.add_enabled(
                !state.doctor_running,
                egui::Button::new(if state.doctor_running {
                    "Running Doctor..."
                } else {
                    "Run Doctor"
                }),
            );
            if doc_btn.clicked() {
                state.doctor_running = true;
                commands.push(UiCommand::RunDoctor {
                    workspace_root: state.workspace_root.clone(),
                    trusted: state.workspace_trusted,
                });
            }

            if ui
                .checkbox(&mut state.control.offline, "Offline Mode")
                .on_hover_text("Fail-closed: refuses cloud model slots when enabled")
                .changed()
            {
                state.agents_notice = Some(if state.control.offline {
                    "Offline mode enabled: cloud slots blocked".into()
                } else {
                    "Offline mode disabled".into()
                });
            }
        });
    });

    if let Some(notice) = &state.agents_notice {
        ui.add_space(4.0);
        ui.label(RichText::new(notice).small().color(theme::ACCENT_SECONDARY));
    }

    ui.separator();

    ScrollArea::vertical()
        .id_salt("hostcode_agents_hub_scroll")
        .show(ui, |ui| {
            // 1. Model Slots & Provider Selection
            section_card(ui, "Model Slots (Fail-Closed Picker)", |ui| {
                let selected_id = state.control.selected.clone();
                let mut select_attempt: Option<String> = None;

                for slot in &state.control.slots {
                    ui.horizontal(|ui| {
                        let is_selected = selected_id.as_deref() == Some(slot.id);
                        let badge_color = if slot.ready {
                            Color32::from_rgb(74, 222, 128)
                        } else {
                            theme::TEXT_MUTED
                        };
                        ui.label(RichText::new(slot.id).strong());
                        ui.label(
                            RichText::new(format!("[{:?}]", slot.kind))
                                .small()
                                .color(theme::TEXT_MUTED),
                        );
                        ui.label(
                            RichText::new(if slot.ready { "ready" } else { "not ready" })
                                .small()
                                .color(badge_color),
                        );
                        if let Some(env_key) = slot.env_key {
                            ui.label(
                                RichText::new(format!("env: {}", env_key))
                                    .monospace()
                                    .small()
                                    .color(theme::TEXT_MUTED),
                            );
                        } else if !slot.endpoint.is_empty() {
                            ui.label(
                                RichText::new(slot.endpoint)
                                    .monospace()
                                    .small()
                                    .color(theme::TEXT_MUTED),
                            );
                        }
                        if ui
                            .selectable_label(is_selected, if is_selected { "Active" } else { "Select" })
                            .clicked()
                        {
                            select_attempt = Some(slot.id.to_string());
                        }
                    });
                }

                if let Some(id) = select_attempt {
                    match state.control.select(&id) {
                        Ok(()) => {
                            state.agent_provider_id = id.clone();
                            state.agents_notice = Some(format!("Selected model slot '{}'", id));
                        }
                        Err(err) => {
                            state.agents_notice = Some(err);
                        }
                    }
                }
            });

            ui.add_space(8.0);

            section_card(ui, "Add your OpenAI-compatible API", |ui| {
                ui.label(
                    RichText::new(
                        "Save provider endpoint and model here. The API key is never stored by HostCode; set it in the named environment variable.",
                    )
                    .small()
                    .color(theme::TEXT_MUTED),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut state.custom_api_name)
                            .desired_width(125.0)
                            .hint_text("Provider name"),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.custom_api_base_url)
                            .desired_width(260.0)
                            .hint_text("https://api.example.com/v1"),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.custom_api_model)
                            .desired_width(145.0)
                            .hint_text("Model ID"),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut state.custom_api_secret_env)
                            .desired_width(195.0)
                            .hint_text("API_KEY_ENV_VAR"),
                    );
                    if ui
                        .button("Save API Profile")
                        .on_hover_text("OpenAI-compatible /chat/completions endpoint; HTTPS only")
                        .clicked()
                    {
                        if let Err(err) = state.add_custom_api_profile() {
                            state.agents_notice = Some(err);
                        }
                    }
                    ui.label(
                        RichText::new("Set the key variable in your OS before launching HostCode")
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                });
                if !state.custom_api_profiles.is_empty() {
                    ui.add_space(4.0);
                    let mut remove_id = None;
                    for profile in &state.custom_api_profiles {
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "{} · {} · {}",
                                profile.name, profile.model, profile.secret_env
                            ));
                            ui.label(
                                RichText::new(&profile.base_url)
                                    .monospace()
                                    .small()
                                    .color(theme::TEXT_MUTED),
                            );
                            if ui.small_button("Remove").clicked() {
                                remove_id = Some(profile.id.clone());
                            }
                        });
                    }
                    if let Some(id) = remove_id {
                        if let Err(err) = state.remove_custom_api_profile(&id) {
                            state.agents_notice = Some(err);
                        }
                    }
                }
            });

            ui.add_space(8.0);

            // 2. Bounded Parallel Teams & Mission Manager
            section_card(ui, "Team Manager & Mission Queue (Bounded Parallelism)", |ui| {
                let (queued, running, done, blocked) = state.control.manager.counts();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Max parallel: {} · Queued: {} · Running: {} · Done: {} · Blocked: {} · Round: {}",
                            state.control.manager.max_parallel,
                            queued,
                            running,
                            done,
                            blocked,
                            if state.control.manager.is_round_open() {
                                "Open"
                            } else {
                                "Closed"
                            }
                        ))
                        .small()
                        .color(theme::TEXT_MUTED),
                    );
                });
                ui.add_space(6.0);

                // Add Team row
                ui.horizontal(|ui| {
                    ui.label("Team:");
                    ui.add(
                        TextEdit::singleline(&mut state.new_team_name)
                            .desired_width(130.0)
                            .hint_text("team name"),
                    );
                    ui.label("Agents (>=2):");
                    ui.add(egui::DragValue::new(&mut state.new_team_agents).range(1..=16));
                    if ui.button("Add Team").clicked() {
                        let name = state.new_team_name.trim().to_string();
                        match state.control.manager.add_team(&name, state.new_team_agents) {
                            Ok(()) => {
                                state.new_mission_team = name.clone();
                                state.agents_notice = Some(format!(
                                    "Added team '{}' ({} agents)",
                                    name, state.new_team_agents
                                ));
                            }
                            Err(e) => state.agents_notice = Some(e),
                        }
                    }
                });

                // Queue Mission row
                ui.horizontal(|ui| {
                    ui.label("Mission:");
                    ui.add(
                        TextEdit::singleline(&mut state.new_mission_title)
                            .desired_width(210.0)
                            .hint_text("mission goal"),
                    );
                    ui.label("Team:");
                    ui.add(
                        TextEdit::singleline(&mut state.new_mission_team)
                            .desired_width(110.0)
                            .hint_text("team"),
                    );
                    if ui.button("Queue").clicked() {
                        let title = state.new_mission_title.trim().to_string();
                        let team = state.new_mission_team.trim().to_string();
                        if title.is_empty() {
                            state.agents_notice = Some("Mission title cannot be empty".into());
                        } else {
                            match state.control.manager.queue(&title, &team) {
                                Ok(id) => {
                                    state.new_mission_title.clear();
                                    state.agents_notice =
                                        Some(format!("Queued mission #{} on '{}'", id, team));
                                }
                                Err(e) => state.agents_notice = Some(e),
                            }
                        }
                    }
                    if ui.button("Start Round").clicked() {
                        let started = state.control.manager.start_round();
                        state.agents_notice = Some(if started == 0 {
                            "No missions started (round already open or queue empty)".into()
                        } else {
                            format!("Started {} mission(s) in current round", started)
                        });
                    }
                    if ui.button("Close Round").clicked() {
                        state.control.manager.close_round();
                        state.agents_notice =
                            Some("Closed round (next round requires explicit Start Round)".into());
                    }
                });

                ui.add_space(6.0);
                let teams_snapshot: Vec<_> = state
                    .control
                    .manager
                    .teams()
                    .iter()
                    .map(|t| format!("{} ({} agents)", t.name, t.agents))
                    .collect();
                if !teams_snapshot.is_empty() {
                    ui.label(
                        RichText::new(format!("Teams: {}", teams_snapshot.join(" · ")))
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                }

                let mut finish_action: Option<(u64, bool)> = None;
                for m in state.control.manager.missions() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("#{}", m.id)).monospace().small());
                        ui.label(&m.title);
                        ui.label(
                            RichText::new(format!("[{} · {:?}]", m.team, m.state))
                                .small()
                                .color(theme::TEXT_MUTED),
                        );
                        if m.state == MissionState::Running {
                            if ui.small_button("Done").clicked() {
                                finish_action = Some((m.id, true));
                            }
                            if ui.small_button("Block").clicked() {
                                finish_action = Some((m.id, false));
                            }
                        }
                    });
                }
                if let Some((id, ok)) = finish_action {
                    state.control.manager.finish(id, ok);
                    state.agents_notice = Some(format!(
                        "Mission #{} marked {}",
                        id,
                        if ok { "Done" } else { "Blocked" }
                    ));
                }
            });

            ui.add_space(8.0);

            // 3. Task Board (Verification-Gated)
            section_card(ui, "Task Board (Proof Required to Close)", |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut state.new_task_title)
                            .desired_width(220.0)
                            .hint_text("New task title..."),
                    );
                    if ui.button("Add Task").clicked() {
                        let title = state.new_task_title.trim().to_string();
                        if !title.is_empty() {
                            let id = state.control.board.add(&title);
                            state.new_task_title.clear();
                            state.agents_notice = Some(format!("Added task #{}", id));
                        }
                    }
                    ui.add(
                        TextEdit::singleline(&mut state.task_proof_input)
                            .desired_width(180.0)
                            .hint_text("Verification proof..."),
                    );
                });

                ui.add_space(4.0);
                let mut activate_id = None;
                let mut verify_id = None;
                let mut block_id = None;

                for task in state.control.board.tasks() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("#{}", task.id)).monospace().small());
                        ui.label(&task.title);
                        ui.label(
                            RichText::new(format!("[{:?}]", task.state))
                                .small()
                                .color(theme::TEXT_MUTED),
                        );
                        if !task.proof.is_empty() {
                            ui.label(
                                RichText::new(format!("proof: {}", task.proof))
                                    .small()
                                    .color(theme::ACCENT_SECONDARY),
                            );
                        }
                        if task.state == TaskState::Open && ui.small_button("Activate").clicked() {
                            activate_id = Some(task.id);
                        }
                        if task.state == TaskState::Active {
                            if ui.small_button("Verify & Close").clicked() {
                                verify_id = Some(task.id);
                            }
                            if ui.small_button("Block").clicked() {
                                block_id = Some(task.id);
                            }
                        }
                    });
                }

                if let Some(id) = activate_id {
                    match state.control.board.activate(id) {
                        Ok(()) => state.agents_notice = Some(format!("Activated task #{}", id)),
                        Err(e) => state.agents_notice = Some(e),
                    }
                }
                if let Some(id) = verify_id {
                    let proof = state.task_proof_input.trim().to_string();
                    match state.control.board.verify_close(id, &proof) {
                        Ok(()) => {
                            state.task_proof_input.clear();
                            state.agents_notice = Some(format!("Verified and closed task #{}", id));
                        }
                        Err(e) => state.agents_notice = Some(e),
                    }
                }
                if let Some(id) = block_id {
                    let why = if state.task_proof_input.trim().is_empty() {
                        "blocked by owner".to_string()
                    } else {
                        state.task_proof_input.trim().to_string()
                    };
                    state.control.board.block(id, &why);
                    state.agents_notice = Some(format!("Marked task #{} blocked", id));
                }
            });

            ui.add_space(8.0);

            // 4. Doctor Diagnostics
            section_card(ui, "Doctor Diagnostics", |ui| {
                let (pass, warn, fail) = state.control.doctor.counts();
                ui.label(
                    RichText::new(format!(
                        "Summary: {} pass · {} warn · {} fail",
                        pass, warn, fail
                    ))
                    .small()
                    .color(theme::TEXT_MUTED),
                );
                ui.add_space(4.0);
                if state.control.doctor.results().is_empty() {
                    ui.label(
                        RichText::new("Click 'Run Doctor' above to check curl, API keys, Ollama, trust, and desktop-control status.")
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                } else {
                    for r in state.control.doctor.results() {
                        let color = match r.health {
                            Health::Pass => Color32::from_rgb(74, 222, 128),
                            Health::Warn => Color32::from_rgb(250, 204, 21),
                            Health::Fail => Color32::from_rgb(248, 113, 113),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!("[{:?}]", r.health))
                                    .monospace()
                                    .small()
                                    .color(color),
                            );
                            ui.label(RichText::new(&r.name).strong().small());
                            ui.label(RichText::new(&r.detail).small().color(theme::TEXT_MUTED));
                        });
                    }
                }
            });

            ui.add_space(8.0);

            // 5. Session Memory (Secret-Refusing)
            section_card(ui, "Session Memory (Secrets Automatically Refused)", |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut state.memory_topic_input)
                            .desired_width(110.0)
                            .hint_text("Topic"),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.memory_text_input)
                            .desired_width(220.0)
                            .hint_text("Note text (no secrets)..."),
                    );
                    if ui.button("Save Note").clicked() {
                        match state
                            .memory
                            .add(&state.memory_topic_input, &state.memory_text_input)
                        {
                            Ok(()) => {
                                state.memory_topic_input.clear();
                                state.memory_text_input.clear();
                                state.agents_notice = Some("Saved session memory note".into());
                            }
                            Err(e) => state.agents_notice = Some(e),
                        }
                    }
                    ui.add(
                        TextEdit::singleline(&mut state.memory_search_input)
                            .desired_width(120.0)
                            .hint_text("Search..."),
                    );
                });

                ui.add_space(4.0);
                let query = state.memory_search_input.trim();
                let notes: Vec<_> = if query.is_empty() {
                    state.memory.notes().iter().collect()
                } else {
                    state.memory.search(query)
                };
                if notes.is_empty() {
                    ui.label(
                        RichText::new("No matching memory notes.")
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                } else {
                    for note in notes {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!("[{}]", note.topic))
                                    .small()
                                    .color(theme::ACCENT_PRIMARY),
                            );
                            ui.label(RichText::new(&note.text).small());
                        });
                    }
                }
            });
        });
}

fn section_card(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    Frame::none()
        .fill(theme::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.label(RichText::new(title).strong());
            ui.add_space(4.0);
            body(ui);
        });
}
