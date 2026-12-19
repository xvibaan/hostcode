use std::path::PathBuf;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::desktop_control::DesktopControlSnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SidebarTab {
    Files,
    Sessions,
    Capabilities,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspaceMode {
    Split,
    EditorOnly,
    AgentOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutSettings {
    pub sidebar_open: bool,
    pub sidebar_tab: SidebarTab,
    pub workspace_mode: WorkspaceMode,
    pub desktop_drawer_open: bool,
}

impl Default for LayoutSettings {
    fn default() -> Self {
        Self {
            sidebar_open: true,
            sidebar_tab: SidebarTab::Files,
            workspace_mode: WorkspaceMode::Split,
            desktop_drawer_open: false,
        }
    }
}

impl LayoutSettings {
    /// Resolves the OS-standard config path via `directories`:
    /// - Windows: `%APPDATA%\hostcode\HostCode\config\layout.json`
    /// - macOS: `~/Library/Application Support/com.hostcode.HostCode/layout.json`
    /// - Linux (XDG): `$XDG_CONFIG_HOME/hostcode/layout.json` (default `~/.config/hostcode/layout.json`)
    fn config_path() -> Option<PathBuf> {
        ProjectDirs::from("com", "hostcode", "HostCode")
            .map(|dirs| dirs.config_dir().join("layout.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_else(|err| {
                warn!("failed to parse layout settings at {:?}: {}", path, err);
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            if let Err(err) = std::fs::create_dir_all(parent) {
                warn!("failed to create config directory {:?}: {}", parent, err);
                return;
            }
        }
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(err) = std::fs::write(&path, json) {
                    warn!("failed to save layout settings to {:?}: {}", path, err);
                }
            }
            Err(err) => warn!("failed to serialize layout settings: {}", err),
        }
    }
}

#[derive(Debug, Clone)]
pub struct EditorTab {
    pub id: usize,
    pub title: String,
    pub path: String,
    pub content: String,
    pub dirty: bool,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: &'static str,
    pub content: String,
}

#[derive(Debug, Clone)]
pub enum UiCommand {
    SendAgentPrompt {
        prompt: String,
        active_file: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    AgentReply(String),
}

pub struct AppState {
    pub workspace_name: String,
    pub layout: LayoutSettings,
    pub layout_dirty: bool,
    pub tabs: Vec<EditorTab>,
    pub active_tab_index: usize,
    pub next_tab_id: usize,
    pub sessions: Vec<String>,
    pub active_session_index: usize,
    pub agent_input: String,
    pub agent_busy: bool,
    pub messages: Vec<ChatMessage>,
    pub status_notice: Option<String>,
    pub desktop_control: DesktopControlSnapshot,
}

impl AppState {
    pub fn new(desktop_control: DesktopControlSnapshot) -> Self {
        let layout = LayoutSettings::load();
        let tabs = vec![
            EditorTab {
                id: 1,
                title: "main.rs".into(),
                path: "crates/host-gui/src/main.rs".into(),
                content: "fn main() {\n    println!(\"HostCode GUI workspace initialized.\");\n}\n"
                    .into(),
                dirty: false,
            },
            EditorTab {
                id: 2,
                title: "notes.md".into(),
                path: "docs/notes.md".into(),
                content: "# HostCode GUI Scratchpad\n\n- Isolated crate: crates/host-gui (binary: hostcode-gui)\n- Cross-platform: Windows, macOS, and Linux (Wayland/X11)\n- Existing workspace crates remain zero-dependency\n- Desktop Control slot reserved and disabled\n"
                    .into(),
                dirty: false,
            },
        ];

        Self {
            workspace_name: "hostcode".into(),
            layout,
            layout_dirty: false,
            tabs,
            active_tab_index: 0,
            next_tab_id: 3,
            sessions: vec![
                "Workspace Setup".into(),
                "Architecture Review".into(),
            ],
            active_session_index: 0,
            agent_input: String::new(),
            agent_busy: false,
            messages: vec![ChatMessage {
                role: "Agent",
                content: "HostCode GUI workspace is ready. Ask a question or edit a tab to test the async Tokio runtime bridge.".into(),
            }],
            status_notice: None,
            desktop_control,
        }
    }

    pub fn active_tab(&self) -> Option<&EditorTab> {
        self.tabs.get(self.active_tab_index)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut EditorTab> {
        self.tabs.get_mut(self.active_tab_index)
    }

    pub fn open_new_tab(&mut self) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let title = format!("untitled_{}.rs", id);
        let path = format!("scratch/{}", title);
        self.tabs.push(EditorTab {
            id,
            title,
            path,
            content: String::new(),
            dirty: true,
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.status_notice = Some("Created new tab".into());
    }

    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active_tab_index = 0;
        } else if self.active_tab_index >= self.tabs.len() {
            self.active_tab_index = self.tabs.len() - 1;
        }
    }

    pub fn mark_active_tab_saved(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.dirty = false;
            let name = tab.title.clone();
            self.status_notice = Some(format!("Marked {} saved (in-memory)", name));
        }
    }

    pub fn mark_layout_dirty(&mut self) {
        self.layout_dirty = true;
    }

    pub fn flush_layout_if_dirty(&mut self) {
        if self.layout_dirty {
            self.layout.save();
            self.layout_dirty = false;
        }
    }
}
