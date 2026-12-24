use egui::{CornerRadius, Frame, Margin, RichText, Stroke, Vec2};

use crate::state::{AppState, WorkspaceMode};
use crate::ui::theme;

/// First screen: big, plain-language actions so a new user knows
/// exactly what to click. Code stays in the editor behind these.
pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    ui.vertical_centered(|ui| {
        ui.add_space(36.0);
        ui.label(
            RichText::new("HostCode")
                .size(40.0)
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
        ui.label(
            RichText::new("Kya karna hai? Neeche ek button dabao.")
                .size(15.0)
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("Folder: {}", state.workspace_name))
                .small()
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(18.0);

        // Agent-first mode choice: pick how the workspace opens,
        // in plain words, before touching any code.
        ui.horizontal(|ui| {
            let modes = [
                ("🤖  Sirf Agent", WorkspaceMode::AgentOnly),
                ("✨  Editor + Agent", WorkspaceMode::Split),
                ("📝  Sirf Editor", WorkspaceMode::EditorOnly),
            ];
            for (label, mode) in modes {
                if ui.button(RichText::new(label).size(14.0)).clicked() {
                    state.layout.workspace_mode = mode;
                    state.mark_layout_dirty();
                }
            }
        });
        ui.add_space(18.0);

        let cards: [(&str, &str); 6] = [
            ("📁  Folder Kholo", "Apna project folder chuno"),
            ("📄  File Kholo", "Ek file khol ke code dekho"),
            ("✏️  Nayi File", "Khali file se shuru karo"),
            ("🤖  Agent", "AI se kaam karwao, chat me bolo"),
            ("💻  Terminal", "Command chalao"),
            ("⚙️  Settings", "Sidebar, terminal aur trust badlo"),
        ];

        let mut clicked: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(720.0);
            for (i, (title, sub)) in cards.iter().enumerate() {
                let resp = Frame::NONE
                    .fill(theme::BG_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(18))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(200.0, 74.0));
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(*title)
                                    .size(17.0)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.label(RichText::new(*sub).color(theme::TEXT_MUTED));
                        });
                    })
                    .response
                    .interact(egui::Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    clicked = Some(i);
                }
            }
        });

        match clicked {
            Some(0) => state.open_folder_dialog(),
            Some(1) => state.open_file_dialog(),
            Some(2) => {
                state.open_new_tab();
                state.layout.workspace_mode = WorkspaceMode::EditorOnly;
                state.mark_layout_dirty();
            }
            Some(3) => {
                state.layout.workspace_mode = WorkspaceMode::AgentOnly;
                state.mark_layout_dirty();
            }
            Some(4) => {
                state.layout.terminal_open = true;
                state.layout.workspace_mode = WorkspaceMode::Split;
                state.mark_layout_dirty();
            }
            Some(5) => {
                state.show_settings = !state.show_settings;
            }
            _ => {}
        }

        ui.add_space(20.0);
        if ui
            .button(RichText::new("▶  Editor kholo").size(15.0))
            .clicked()
        {
            state.layout.workspace_mode = WorkspaceMode::Split;
            state.mark_layout_dirty();
        }
    });

    if state.show_settings {
        let mut open = true;
        egui::Window::new("Settings")
            .open(&mut open)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.checkbox(&mut state.layout.sidebar_open, "Sidebar dikhao (files ki list)");
                ui.checkbox(&mut state.layout.terminal_open, "Terminal dikhao");
                ui.checkbox(
                    &mut state.workspace_trusted,
                    "Folder par bharosa (agent/terminal ke liye zaroori)",
                );
                ui.separator();
                ui.label("Band karne ke liye upar X dabao. Setting apne aap save hoti hai.");
            });
        if !open {
            state.show_settings = false;
            state.mark_layout_dirty();
        }
    }
}
