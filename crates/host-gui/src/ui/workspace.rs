use egui::{Align, Frame, Key, Layout, Margin, RichText, ScrollArea, TextEdit, Vec2};

use crate::state::{AppState, ChatMessage, UiCommand, WorkspaceMode};
use crate::ui::theme;

pub fn render(ctx: &egui::Context, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    egui::CentralPanel::default()
        .frame(Frame::none().fill(theme::BG_CANVAS).inner_margin(Margin::same(10.0)))
        .show(ctx, |ui| match state.layout.workspace_mode {
            WorkspaceMode::Split => {
                ui.columns(2, |cols| {
                    render_editor(&mut cols[0], state);
                    render_agent(&mut cols[1], state, commands);
                });
            }
            WorkspaceMode::EditorOnly => render_editor(ui, state),
            WorkspaceMode::AgentOnly => render_agent(ui, state, commands),
        });
}

fn render_editor(ui: &mut egui::Ui, state: &mut AppState) {
    ui.horizontal(|ui| {
        let mut clicked: Option<usize> = None;
        let mut closed: Option<usize> = None;
        for (idx, tab) in state.tabs.iter().enumerate() {
            let label = if tab.dirty {
                format!("\u{2022} {}", tab.title)
            } else {
                tab.title.clone()
            };
            if ui
                .selectable_label(idx == state.active_tab_index, label)
                .clicked()
            {
                clicked = Some(idx);
            }
            if ui.small_button("\u{d7}").clicked() {
                closed = Some(idx);
            }
        }
        if ui.button("+").clicked() {
            state.open_new_tab();
        }
        if let Some(idx) = clicked {
            state.active_tab_index = idx;
        }
        if let Some(idx) = closed {
            state.close_tab(idx);
        }
    });
    ui.separator();

    if let Some(tab) = state.active_tab_mut() {
        ui.label(RichText::new(&tab.path).small().color(theme::TEXT_MUTED));
        ui.add_space(4.0);
        let editor = TextEdit::multiline(&mut tab.content)
            .font(egui::TextStyle::Monospace)
            .desired_rows(28)
            .desired_width(f32::INFINITY);
        if ui.add_sized(Vec2::new(ui.available_width(), ui.available_height()), editor).changed() {
            tab.dirty = true;
        }
    } else {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new("No editor tabs open").color(theme::TEXT_MUTED));
        });
    }
}

fn render_agent(ui: &mut egui::Ui, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    ui.label(RichText::new("AGENT").small().color(theme::TEXT_MUTED));
    ui.add_space(4.0);

    let available = ui.available_height();
    let composer_height = 92.0;
    let stream_height = (available - composer_height).max(120.0);

    ScrollArea::vertical()
        .max_height(stream_height)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for msg in &state.messages {
                Frame::none()
                    .fill(theme::BG_SURFACE)
                    .rounding(8.0)
                    .inner_margin(Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(msg.role)
                                .small()
                                .color(theme::ACCENT_SECONDARY),
                        );
                        ui.label(&msg.content);
                    });
                ui.add_space(6.0);
            }
            if state.agent_busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Agent is working..." );
                });
            }
        });

    ui.separator();
    let prompt_id = ui.make_persistent_id("hostcode_agent_prompt");
    let response = ui.add(
        TextEdit::multiline(&mut state.agent_input)
            .id(prompt_id)
            .hint_text("Ask the agent... (Enter to send, Shift+Enter for newline)")
            .desired_rows(3)
            .desired_width(f32::INFINITY),
    );

    let enter_pressed = response.has_focus()
        && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);

    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let can_send = !state.agent_busy && !state.agent_input.trim().is_empty();
        let send_clicked = ui.add_enabled(can_send, egui::Button::new("Send")).clicked();
        if (send_clicked || enter_pressed) && can_send {
            let prompt = state.agent_input.trim().to_owned();
            state.agent_input.clear();
            state.agent_busy = true;
            state.messages.push(ChatMessage {
                role: "You",
                content: prompt.clone(),
            });
            commands.push(UiCommand::SendAgentPrompt {
                prompt,
                active_file: state.active_tab().map(|tab| tab.path.clone()),
            });
        }
    });
}
