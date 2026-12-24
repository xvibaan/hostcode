use std::path::PathBuf;

use egui::{Key, KeyboardShortcut, Modifiers};
use tokio::runtime::Handle;

use crate::desktop_control::{self, DesktopControlProvider};
use crate::runtime::{RuntimeBridge, RuntimeEvent, UiCommand};
use crate::state::{AppState, ChatMessage, DownloadStatus, TerminalEntry, WorkspaceMode};
use crate::ui;

pub struct HostCodeApp {
    state: AppState,
    runtime: RuntimeBridge,
    _desktop_control: Box<dyn DesktopControlProvider>,
}

impl HostCodeApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        tokio_handle: Handle,
        startup_files: Vec<PathBuf>,
    ) -> Self {
        let provider = desktop_control::default_provider();
        let mut state = AppState::new(provider.snapshot(), startup_files);
        let renderer = crate::platform::describe_active_renderer(cc);
        tracing::info!("{}", renderer.detail_line);
        eprintln!("HostCode: {}", renderer.detail_line);
        crate::log_startup(&renderer.detail_line);
        state.renderer_label = renderer.status_label;
        let runtime = RuntimeBridge::spawn(tokio_handle, cc.egui_ctx.clone());

        // Probe local Ollama loopback on startup (read-only local check; no downloads).
        runtime.send(UiCommand::RefreshOllamaModels {
            endpoint: state.ollama_endpoint.clone(),
        });

        Self {
            state,
            runtime,
            _desktop_control: provider,
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let toggle_palette = KeyboardShortcut::new(Modifiers::COMMAND, Key::K);
        let toggle_sidebar = KeyboardShortcut::new(Modifiers::COMMAND, Key::B);
        let toggle_terminal = KeyboardShortcut::new(Modifiers::COMMAND, Key::J);
        let toggle_overview = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::O);
        let toggle_overview_max = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::M);
        let toggle_desktop = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::D);
        let new_tab = KeyboardShortcut::new(Modifiers::COMMAND, Key::N);
        let open_file = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
        let close_tab = KeyboardShortcut::new(Modifiers::COMMAND, Key::W);
        let save_tab = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        let save_as_tab = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
        let mode_split = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num1);
        let mode_editor = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num2);
        let mode_agent = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num3);
        let mode_agents_hub = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num4);
        let mode_downloads = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num5);
        let mode_research = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num6);

        ctx.input_mut(|i| {
            if i.consume_shortcut(&toggle_palette) {
                self.state.command_palette_open = !self.state.command_palette_open;
            }
            if i.consume_shortcut(&toggle_overview) {
                self.state.layout.overview_open = !self.state.layout.overview_open;
                self.state.mark_layout_dirty();
            }
            if i.consume_shortcut(&toggle_overview_max) {
                self.state.layout.overview_open = true;
                self.state.layout.overview_maximized = !self.state.layout.overview_maximized;
                self.state.mark_layout_dirty();
            }
            if i.consume_shortcut(&toggle_sidebar) {
                self.state.layout.sidebar_open = !self.state.layout.sidebar_open;
                self.state.mark_layout_dirty();
            }
            if i.consume_shortcut(&toggle_terminal) {
                self.state.layout.terminal_open = !self.state.layout.terminal_open;
                self.state.mark_layout_dirty();
            }
            if i.consume_shortcut(&toggle_desktop) {
                self.state.layout.desktop_drawer_open = !self.state.layout.desktop_drawer_open;
                self.state.mark_layout_dirty();
            }
            if i.consume_shortcut(&new_tab) {
                self.state.open_new_tab();
            }
            if i.consume_shortcut(&open_file) {
                self.state.open_file_dialog();
            }
            if i.consume_shortcut(&close_tab) && !self.state.tabs.is_empty() {
                let idx = self.state.active_tab_index;
                self.state.request_close_tab(idx);
            }
            if i.consume_shortcut(&save_as_tab) && !self.state.tabs.is_empty() {
                let idx = self.state.active_tab_index;
                self.state.open_save_as_dialog(idx);
            } else if i.consume_shortcut(&save_tab) {
                let _ = self.state.save_active_tab();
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
            if i.consume_shortcut(&mode_agents_hub) {
                self.state.layout.workspace_mode = WorkspaceMode::Agents;
                self.state.mark_layout_dirty();
            }
            if i.consume_shortcut(&mode_downloads) {
                self.state.layout.workspace_mode = WorkspaceMode::Downloads;
                self.state.mark_layout_dirty();
            }
            if i.consume_shortcut(&mode_research) {
                self.state.layout.workspace_mode = WorkspaceMode::Research;
                self.state.mark_layout_dirty();
            }
        });
    }

    fn apply_runtime_event(&mut self, event: RuntimeEvent) {
        match event {
            RuntimeEvent::AgentReply {
                session_id,
                content,
                events,
                checkpoint,
            } => {
                if let Some(session) = self.state.sessions.iter_mut().find(|s| s.id == session_id) {
                    session.messages.push(ChatMessage {
                        role: "Agent".into(),
                        content,
                        events,
                    });
                    if checkpoint.is_some() {
                        session.last_checkpoint = checkpoint;
                    }
                }
                self.state.agent_busy = false;
                self.state.sessions_dirty = true;
            }
            RuntimeEvent::AgentError { session_id, error } => {
                if let Some(session) = self.state.sessions.iter_mut().find(|s| s.id == session_id) {
                    session.messages.push(ChatMessage {
                        role: "Error".into(),
                        content: error.clone(),
                        events: Vec::new(),
                    });
                    self.state.sessions_dirty = true;
                }
                self.state.status_notice = Some(error);
                self.state.agent_busy = false;
            }
            RuntimeEvent::TerminalFinished {
                command_line,
                status,
                stdout,
                stderr,
                truncated,
                error,
            } => {
                self.state.terminal_entries.push(TerminalEntry {
                    command_line,
                    status,
                    stdout,
                    stderr,
                    truncated,
                    error,
                });
                if self.state.terminal_entries.len() > 200 {
                    self.state.terminal_entries.remove(0);
                }
                self.state.terminal_busy = false;
            }
            RuntimeEvent::DoctorFinished { checks } => {
                self.state.control.doctor.clear();
                for (name, health, detail) in checks {
                    self.state.control.doctor.check(&name, health, &detail);
                }
                self.state.doctor_running = false;
                let (p, w, f) = self.state.control.doctor.counts();
                self.state.agents_notice = Some(format!(
                    "Doctor finished: {} pass, {} warn, {} fail",
                    p, w, f
                ));
            }
            RuntimeEvent::OllamaModelsRefreshed {
                reachable,
                models,
                detail,
            } => {
                self.state.ollama_reachable = reachable;
                self.state.ollama_status_detail = detail;
                if let Some(slot) = self
                    .state
                    .control
                    .slots
                    .iter_mut()
                    .find(|s| s.id == "ollama-local")
                {
                    slot.ready = reachable && !models.is_empty();
                }
                self.state.ollama_models = models;
            }
            RuntimeEvent::DownloadProgress {
                task_id,
                downloaded_bytes,
                total_bytes,
                status_text,
            } => {
                if let Some(task) = self
                    .state
                    .download_tasks
                    .iter_mut()
                    .find(|t| t.id == task_id)
                {
                    task.downloaded_bytes = downloaded_bytes;
                    task.total_bytes = total_bytes;
                    task.status_text = status_text;
                }
            }
            RuntimeEvent::DownloadFinished { task_id, result } => {
                let mut should_refresh_ollama = false;
                if let Some(task) = self
                    .state
                    .download_tasks
                    .iter_mut()
                    .find(|t| t.id == task_id)
                {
                    match result {
                        Ok(receipt) => {
                            task.status = DownloadStatus::Completed;
                            task.downloaded_bytes = receipt.bytes;
                            task.total_bytes = Some(receipt.bytes);
                            task.status_text = "Completed".into();
                            task.saved_path = receipt.saved_path;
                            task.sha256 = receipt.sha256;
                            if receipt.label.starts_with("ollama:") {
                                should_refresh_ollama = true;
                            }
                            self.state.downloads_notice =
                                Some(format!("Download completed: {}", receipt.label));
                        }
                        Err(err) => {
                            if err.to_ascii_lowercase().contains("cancelled") {
                                task.status = DownloadStatus::Cancelled;
                                task.status_text = "Cancelled".into();
                            } else {
                                task.status = DownloadStatus::Failed(err.clone());
                                task.status_text = "Failed".into();
                            }
                            self.state.downloads_notice = Some(err);
                        }
                    }
                }
                self.state.refresh_downloaded_files();
                if should_refresh_ollama {
                    self.runtime.send(UiCommand::RefreshOllamaModels {
                        endpoint: self.state.ollama_endpoint.clone(),
                    });
                }
            }
            RuntimeEvent::WebSearchFinished { results } => {
                self.state.research_busy = false;
                match results {
                    Ok(results) => {
                        self.state.research_results = results;
                        self.state.research_page = None;
                        self.state.research_notice = None;
                    }
                    Err(error) => self.state.research_notice = Some(error),
                }
            }
            RuntimeEvent::WebPageFinished { page } => {
                self.state.research_busy = false;
                match page {
                    Ok(page) => {
                        self.state.research_url = page.url.clone();
                        self.state.research_page = Some(page);
                        self.state.research_notice = None;
                    }
                    Err(error) => self.state.research_notice = Some(error),
                }
            }
        }
    }
}

impl eframe::App for HostCodeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.handle_shortcuts(ui.ctx());

        for event in self.runtime.drain_events() {
            self.apply_runtime_event(event);
        }

        for cmd in ui::render_app(ui, &mut self.state) {
            self.runtime.send(cmd);
        }

        self.state.flush_layout_if_dirty();
        self.state.flush_agent_sessions_if_dirty();
    }
}
