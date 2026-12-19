use egui::{Frame, Key, Margin, RichText, Rounding, ScrollArea, Stroke, TextEdit};

use crate::platform;
use crate::state::{AppState, ChatMessage, UiCommand, WorkspaceMode};
use crate::ui::theme;

pub fn render(ctx: &egui::Context, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    egui::CentralPanel::default()
        .frame(Frame::none().fill(theme::BG_CANVAS).inner_margin(Margin::same(8.0)))
        .show(ctx, |ui| match state.layout.workspace_mode {
            WorkspaceMode::EditorOnly => render_editor_pane(ui, state),
            WorkspaceMode::AgentOnly => render_agent_pane(ui, state, commands),
            WorkspaceMode::Split => {
                egui::SidePanel::right("hostcode_agent_split")
                    .resizable(true)
                    .default_width(390.0)
                    .width_range(280.0..=660.0)
                    .frame(
                        Frame::none()
                            .fill(theme::BG_PANEL)
                            .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::same(10.0)),
                    )
                    .show_inside(ui, |ui| {
                        render_agent_pane(ui, state, commands);
                    });

                egui::CentralPanel::default()
                    .frame(
                        Frame::none()
                            .fill(theme::BG_PANEL)
                            .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::same(10.0)),
                    )
                    .show_inside(ui, |ui| {
                        render_editor_pane(ui, state);
                    });
            }
        });
}

fn render_editor_pane(ui: &mut egui::Ui, state: &mut AppState) {
    let cmd_key = platform::cmd_key_label();
    let mut tab_to_select: Option<usize> = None;
    let mut tab_to_close: Option<usize> = None;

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
        state.close_tab(idx);
    }

    ui.separator();

    if let Some(tab) = state.active_tab_mut() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&tab.path).small().color(theme::TEXT_MUTED));
            if tab.dirty {
                ui.label(RichText::new("Modified").small().color(theme::ACCENT_SECONDARY));
            }
        });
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
                    tab.dirty = true;
                }
            });
    } else {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(RichText::new("No open tabs").color(theme::TEXT_MUTED));
            if ui.button("Create New Tab").clicked() {
                state.open_new_tab();
            }
        });
    }
}

fn render_agent_pane(ui: &mut egui::Ui, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Agent Stream").strong());
        if state.agent_busy {
            ui.label(RichText::new("Working...").small().color(theme::ACCENT_SECONDARY));
        }
    });
    ui.separator();

    let composer_reserve = 56.0;
    let stream_height = (ui.available_height() - composer_reserve).max(120.0);

    ScrollArea::vertical()
        .id_salt("hostcode_agent_scroll")
        .max_height(stream_height)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for msg in &state.messages {
                let role_color = if msg.role == "You" {
                    theme::ACCENT_SECONDARY
                } else {
                    theme::ACCENT_PRIMARY
                };

                Frame::none()
                    .fill(theme::BG_SURFACE)
                    .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(msg.role).strong().small().color(role_color));
                        ui.add_space(2.0);
                        ui.label(&msg.content);
                    });
                ui.add_space(6.0);
            }
        });

    ui.separator();

    ui.horizontal(|ui| {
        let input_width = (ui.available_width() - 70.0).max(120.0);
        let input_resp = ui.add(
            TextEdit::singleline(&mut state.agent_input)
                .hint_text("Ask HostCode Agent...")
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
            let active_file = state.active_tab().map(|t| t.path.clone());

            state.messages.push(ChatMessage {
                role: "You",
                content: prompt.clone(),
            });
            state.agent_busy = true;
            commands.push(UiCommand::SendAgentPrompt {
                prompt,
                active_file,
            });
        }
    });
}
