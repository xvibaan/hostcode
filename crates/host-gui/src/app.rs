use egui::{Key, KeyboardShortcut, Modifiers};
use tokio::runtime::Handle;

use crate::desktop_control::{self, DesktopControlProvider};
use crate::runtime::RuntimeBridge;
use crate::state::{AppState, ChatMessage, RuntimeEvent, WorkspaceMode};
use crate::ui;

pub struct HostCodeApp {
    state: AppState,
    runtime: RuntimeBridge,
    _desktop_control: Box<dyn DesktopControlProvider>,
}

impl HostCodeApp {
    pub fn new(cc: &eframe::CreationContext<'_>, tokio_handle: Handle) -> Self {
        let provider = desktop_control::default_provider();
        let state = AppState::new(provider.snapshot());
        let runtime = RuntimeBridge::spawn(tokio_handle, cc.egui_ctx.clone());

        Self {
            state,
            runtime,
            _desktop_control: provider,
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let toggle_sidebar = KeyboardShortcut::new(Modifiers::COMMAND, Key::B);
        let toggle_desktop = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::D);
        let new_tab = KeyboardShortcut::new(Modifiers::COMMAND, Key::N);
        let close_tab = KeyboardShortcut::new(Modifiers::COMMAND, Key::W);
        let save_tab = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        let mode_split = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num1);
        let mode_editor = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num2);
        let mode_agent = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num3);

        ctx.input_mut(|i| {
            if i.consume_shortcut(&toggle_sidebar) {
                self.state.layout.sidebar_open = !self.state.layout.sidebar_open;
                self.state.mark_layout_dirty();
            }
            if i.consume_shortcut(&toggle_desktop) {
                self.state.layout.desktop_drawer_open = !self.state.layout.desktop_drawer_open;
                self.state.mark_layout_dirty();
            }
            if i.consume_shortcut(&new_tab) {
                self.state.open_new_tab();
            }
            if i.consume_shortcut(&close_tab) && !self.state.tabs.is_empty() {
                let idx = self.state.active_tab_index;
                self.state.close_tab(idx);
            }
            if i.consume_shortcut(&save_tab) {
                self.state.mark_active_tab_saved();
            }
            if i.consume_shortcut(&mode_split) {
                self.state.layout.workspace_mode = WorkspaceMode::Split;
                self.state.mark_layout_dirty();
            }
            if i.consume_shortcut(&mode_editor) {
                self.state.layout.workspace_mode = WorkspaceMode::EditorOnly;
                self.state.mark_layout_dirty();
            }
            if i.consume_shortcut(&mode_agent) {
                self.state.layout.workspace_mode = WorkspaceMode::AgentOnly;
                self.state.mark_layout_dirty();
            }
        });
    }
}

impl eframe::App for HostCodeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_shortcuts(ctx);

        for event in self.runtime.drain_events() {
            match event {
                RuntimeEvent::AgentReply(reply) => {
                    self.state.messages.push(ChatMessage {
                        role: "Agent",
                        content: reply,
                    });
                    self.state.agent_busy = false;
                }
            }
        }

        for cmd in ui::render_app(ctx, &mut self.state) {
            self.runtime.send(cmd);
        }

        self.state.flush_layout_if_dirty();
    }
}
