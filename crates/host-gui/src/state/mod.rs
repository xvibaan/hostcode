//! Application state for `host-gui`.
//!
//! Holds editor tabs with real disk paths & dirty tracking, workspace explorer,
//! trust-gated terminal history, multi-session agent state, `host_ai_api`
//! control/manager/board/doctor/memory state, download tasks, and the reserved
//! (disabled) desktop-control snapshot.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use host_ai_api::control::ControlState;
use host_ai_api::memory::Memory;
use host_ai_api::provider;
use host_core::explorer::{self, Entry as ExplorerEntry, ExplorerOptions};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::desktop_control::DesktopControlSnapshot;
use crate::downloads::{
    default_catalog, default_download_dir, scan_downloaded_files, CatalogItem, DownloadedFileEntry,
    HardwareRecommendation,
};
use crate::editor_io::{
    display_path, list_directory_entries, read_text_file, resolve_user_path, title_from_path,
    write_text_file_atomic, DirEntryItem,
};
use crate::runtime::AgentRunMode;
use host_agent::research::{BrowserPage, ResearchResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SidebarTab {
    Files,
    Sessions,
    Agents,
    Downloads,
    Capabilities,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspaceMode {
    Split,
    EditorOnly,
    AgentOnly,
    Agents,
    Downloads,
    Research,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutSettings {
    pub sidebar_open: bool,
    pub sidebar_tab: SidebarTab,
    pub workspace_mode: WorkspaceMode,
    #[serde(default = "default_true")]
    pub terminal_open: bool,
    /// Always defaults to false; desktop-control remains disabled.
    pub desktop_drawer_open: bool,
    #[serde(default)]
    pub last_workspace_root: Option<String>,
}

fn default_true() -> bool {
    true
}

impl Default for LayoutSettings {
    fn default() -> Self {
        Self {
            sidebar_open: true,
            sidebar_tab: SidebarTab::Files,
            workspace_mode: WorkspaceMode::Split,
            terminal_open: true,
            desktop_drawer_open: false,
            last_workspace_root: None,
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
    /// `None` for unsaved scratch/untitled tabs; `Some(PathBuf)` for disk-backed files.
    pub path: Option<PathBuf>,
    pub content: String,
    pub saved_content: String,
    pub dirty: bool,
    pub last_error: Option<String>,
}

impl EditorTab {
    pub fn display_path(&self, workspace_root: &Path) -> String {
        match &self.path {
            Some(p) => display_path(workspace_root, p),
            None => format!("unsaved://{}", self.title),
        }
    }

    pub fn recompute_dirty(&mut self) {
        self.dirty = self.content != self.saved_content || self.path.is_none();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileDialogKind {
    OpenFile,
    SaveAs { tab_index: usize },
    OpenFolder,
}

#[derive(Debug, Clone)]
pub struct FileDialogState {
    pub kind: FileDialogKind,
    pub current_dir: PathBuf,
    pub path_input: String,
    pub filename_input: String,
    pub show_hidden: bool,
    pub entries: Vec<DirEntryItem>,
    pub error: Option<String>,
}

impl FileDialogState {
    pub fn new(kind: FileDialogKind, start_dir: PathBuf, initial_filename: String) -> Self {
        let mut s = Self {
            kind,
            current_dir: start_dir.clone(),
            path_input: start_dir.to_string_lossy().to_string(),
            filename_input: initial_filename,
            show_hidden: false,
            entries: Vec::new(),
            error: None,
        };
        s.refresh_entries();
        s
    }

    pub fn refresh_entries(&mut self) {
        match list_directory_entries(&self.current_dir, self.show_hidden) {
            Ok(entries) => {
                self.entries = entries;
                self.error = None;
            }
            Err(e) => {
                self.entries.clear();
                self.error = Some(e);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: &'static str,
    pub content: String,
    pub events: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AgentSession {
    pub id: usize,
    pub title: String,
    pub messages: Vec<ChatMessage>,
    pub last_checkpoint: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TerminalEntry {
    pub command_line: String,
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadStatus {
    Running,
    Completed,
    Failed(String),
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct DownloadTaskState {
    pub id: usize,
    pub label: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub status_text: String,
    pub status: DownloadStatus,
    pub saved_path: Option<PathBuf>,
    pub sha256: Option<String>,
}

pub struct AppState {
    pub workspace_root: PathBuf,
    pub workspace_name: String,
    /// Fail-closed by default: terminal execution and live agent calls require explicit trust.
    pub workspace_trusted: bool,
    pub layout: LayoutSettings,
    pub layout_dirty: bool,

    // Editor & Explorer
    pub tabs: Vec<EditorTab>,
    pub active_tab_index: usize,
    pub next_tab_id: usize,
    pub explorer_entries: Vec<ExplorerEntry>,
    pub explorer_show_hidden: bool,
    pub file_dialog: Option<FileDialogState>,
    pub pending_close_tab: Option<usize>,

    // Terminal panel
    pub terminal_entries: Vec<TerminalEntry>,
    pub terminal_input: String,
    pub terminal_history: Vec<String>,
    pub terminal_history_cursor: Option<usize>,
    pub terminal_busy: bool,

    // Agent chat & sessions
    pub sessions: Vec<AgentSession>,
    pub active_session_index: usize,
    pub next_session_id: usize,
    pub agent_input: String,
    pub agent_busy: bool,
    pub agent_mode: AgentRunMode,
    pub agent_provider_id: String,
    pub agent_model: String,
    pub agent_allow_write: bool,
    pub agent_allow_run: bool,
    pub agent_approve_side_effects: bool,

    // Read-only public web research and page preview.
    pub research_query: String,
    pub research_url: String,
    pub research_busy: bool,
    pub research_results: Vec<ResearchResult>,
    pub research_page: Option<BrowserPage>,
    pub research_notice: Option<String>,

    // Agents hub (backed by host_ai_api)
    pub control: ControlState,
    pub memory: Memory,
    pub doctor_running: bool,
    pub new_team_name: String,
    pub new_team_agents: usize,
    pub new_mission_title: String,
    pub new_mission_team: String,
    pub new_task_title: String,
    pub task_proof_input: String,
    pub memory_topic_input: String,
    pub memory_text_input: String,
    pub memory_search_input: String,
    pub agents_notice: Option<String>,

    // Downloads hub
    pub hardware_rec: HardwareRecommendation,
    pub catalog: Vec<CatalogItem>,
    pub download_dir: PathBuf,
    pub download_tasks: Vec<DownloadTaskState>,
    pub next_download_id: usize,
    pub downloaded_files: Vec<DownloadedFileEntry>,
    pub ollama_endpoint: String,
    pub ollama_reachable: bool,
    pub ollama_models: Vec<String>,
    pub ollama_status_detail: String,
    pub custom_ollama_tag: String,
    pub custom_download_url: String,
    pub custom_download_filename: String,
    pub custom_download_sha256: String,
    pub downloads_notice: Option<String>,

    // Status & reserved desktop control
    pub status_notice: Option<String>,
    pub renderer_label: String,
    pub desktop_control: DesktopControlSnapshot,
}

impl AppState {
    pub fn new(desktop_control: DesktopControlSnapshot, startup_files: Vec<PathBuf>) -> Self {
        let mut layout = LayoutSettings::load();
        // Enforce desktop-control drawer off on startup unless explicitly toggled by user.
        layout.desktop_drawer_open = false;

        let workspace_root = layout
            .last_workspace_root
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));

        let workspace_name = title_from_path(&workspace_root);
        let control = ControlState::new();

        // Pick first configured cloud provider, otherwise local ollama.
        let routed = provider::route();
        let (default_provider_id, default_model) = routed
            .first()
            .map(|p| (p.id.to_string(), p.default_model.to_string()))
            .unwrap_or_else(|| ("ollama".into(), "qwen2.5-coder:3b".into()));

        let download_dir = default_download_dir();
        let downloaded_files = scan_downloaded_files(&download_dir);
        let hardware_rec = HardwareRecommendation::detect();

        let mut state = Self {
            workspace_root: workspace_root.clone(),
            workspace_name,
            workspace_trusted: false,
            layout,
            layout_dirty: false,
            tabs: Vec::new(),
            active_tab_index: 0,
            next_tab_id: 1,
            explorer_entries: Vec::new(),
            explorer_show_hidden: false,
            file_dialog: None,
            pending_close_tab: None,
            terminal_entries: Vec::new(),
            terminal_input: String::new(),
            terminal_history: Vec::new(),
            terminal_history_cursor: None,
            terminal_busy: false,
            sessions: vec![AgentSession {
                id: 1,
                title: "Main Session".into(),
                messages: vec![ChatMessage {
                    role: "Agent",
                    content: "HostCode GUI is connected to host-core, host-ai-api, and host-agent. Use Mission Plan offline immediately, or grant Workspace Trust for live Chat, Tool Loop, and Terminal commands.".into(),
                    events: Vec::new(),
                }],
                last_checkpoint: None,
            }],
            active_session_index: 0,
            next_session_id: 2,
            agent_input: String::new(),
            agent_busy: false,
            agent_mode: AgentRunMode::MissionPlan,
            agent_provider_id: default_provider_id,
            agent_model: default_model,
            agent_allow_write: false,
            agent_allow_run: false,
            agent_approve_side_effects: false,
            research_query: String::new(),
            research_url: String::new(),
            research_busy: false,
            research_results: Vec::new(),
            research_page: None,
            research_notice: None,
            control,
            memory: Memory::new(),
            doctor_running: false,
            new_team_name: "core-team".into(),
            new_team_agents: 2,
            new_mission_title: String::new(),
            new_mission_team: "core-team".into(),
            new_task_title: String::new(),
            task_proof_input: String::new(),
            memory_topic_input: String::new(),
            memory_text_input: String::new(),
            memory_search_input: String::new(),
            agents_notice: None,
            hardware_rec,
            catalog: default_catalog(),
            download_dir,
            download_tasks: Vec::new(),
            next_download_id: 1,
            downloaded_files,
            ollama_endpoint: "http://127.0.0.1:11434".into(),
            ollama_reachable: false,
            ollama_models: Vec::new(),
            ollama_status_detail: "Not checked yet".into(),
            custom_ollama_tag: "qwen2.5-coder:3b".into(),
            custom_download_url: String::new(),
            custom_download_filename: String::new(),
            custom_download_sha256: String::new(),
            downloads_notice: None,
            status_notice: None,
            renderer_label: crate::platform::os_label().to_string(),
            desktop_control,
        };

        state.refresh_explorer();

        for file in startup_files {
            let resolved = resolve_user_path(&state.workspace_root, &file.to_string_lossy());
            let _ = state.open_file_from_disk(&resolved);
        }

        if state.tabs.is_empty() {
            // Try opening README.md or Cargo.toml from the current workspace if present;
            // otherwise start with a clean untitled buffer.
            let candidate = ["README.md", "Cargo.toml"]
                .iter()
                .map(|name| state.workspace_root.join(name))
                .find(|p| p.is_file());
            if let Some(path) = candidate {
                let _ = state.open_file_from_disk(&path);
            } else {
                state.open_new_tab();
            }
        }

        state
    }

    pub fn refresh_explorer(&mut self) {
        let opts = ExplorerOptions {
            show_hidden: self.explorer_show_hidden,
            ..ExplorerOptions::default()
        };
        self.explorer_entries = explorer::explore(&self.workspace_root, opts);
    }

    pub fn refresh_downloaded_files(&mut self) {
        self.downloaded_files = scan_downloaded_files(&self.download_dir);
    }

    pub fn set_workspace_root(&mut self, dir: PathBuf) -> Result<(), String> {
        if !dir.is_dir() {
            return Err(format!("'{}' is not a directory", dir.display()));
        }
        let canonical = dir.canonicalize().unwrap_or(dir);
        self.workspace_name = title_from_path(&canonical);
        self.layout.last_workspace_root = Some(canonical.to_string_lossy().to_string());
        self.workspace_root = canonical;
        // Fail-closed: changing workspace resets trust until explicitly granted again.
        self.workspace_trusted = false;
        self.mark_layout_dirty();
        self.refresh_explorer();
        self.status_notice = Some(format!(
            "Opened workspace '{}' (untrusted by default)",
            self.workspace_name
        ));
        Ok(())
    }

    pub fn active_tab(&self) -> Option<&EditorTab> {
        self.tabs.get(self.active_tab_index)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut EditorTab> {
        self.tabs.get_mut(self.active_tab_index)
    }

    pub fn active_session(&self) -> Option<&AgentSession> {
        self.sessions.get(self.active_session_index)
    }

    pub fn active_session_mut(&mut self) -> Option<&mut AgentSession> {
        self.sessions.get_mut(self.active_session_index)
    }

    pub fn create_new_session(&mut self) {
        let id = self.next_session_id;
        self.next_session_id += 1;
        self.sessions.push(AgentSession {
            id,
            title: format!("Session {}", id),
            messages: vec![ChatMessage {
                role: "Agent",
                content: "New agent session ready.".into(),
                events: Vec::new(),
            }],
            last_checkpoint: None,
        });
        self.active_session_index = self.sessions.len().saturating_sub(1);
    }

    pub fn open_new_tab(&mut self) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let title = format!("untitled_{}.rs", id);
        self.tabs.push(EditorTab {
            id,
            title,
            path: None,
            content: String::new(),
            saved_content: String::new(),
            dirty: true,
            last_error: None,
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.status_notice = Some("Created new untitled tab".into());
    }

    /// Open a file from disk into a tab, or focus its existing tab if already open.
    pub fn open_file_from_disk(&mut self, path: &Path) -> Result<usize, String> {
        let normalized = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if let Some(existing_idx) = self.tabs.iter().position(|t| {
            t.path
                .as_ref()
                .map(|p| p.canonicalize().unwrap_or_else(|_| p.clone()) == normalized)
                .unwrap_or(false)
        }) {
            self.active_tab_index = existing_idx;
            self.status_notice = Some(format!(
                "Switched to open tab {}",
                display_path(&self.workspace_root, &normalized)
            ));
            return Ok(existing_idx);
        }

        let content = read_text_file(&normalized)?;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let title = title_from_path(&normalized);
        self.tabs.push(EditorTab {
            id,
            title,
            path: Some(normalized.clone()),
            saved_content: content.clone(),
            content,
            dirty: false,
            last_error: None,
        });
        let idx = self.tabs.len() - 1;
        self.active_tab_index = idx;
        self.status_notice = Some(format!(
            "Opened {}",
            display_path(&self.workspace_root, &normalized)
        ));
        Ok(idx)
    }

    /// Save the active tab to disk. If the tab has no path yet, opens the Save As dialog.
    pub fn save_active_tab(&mut self) -> Result<bool, String> {
        let idx = self.active_tab_index;
        let Some(tab) = self.tabs.get(idx) else {
            return Ok(false);
        };
        if let Some(path) = tab.path.clone() {
            self.save_tab_to_path(idx, &path)?;
            Ok(true)
        } else {
            self.open_save_as_dialog(idx);
            Ok(false)
        }
    }

    /// Save tab `idx` to `target_path` atomically on disk, updating path/title/dirty state.
    pub fn save_tab_to_path(&mut self, idx: usize, target_path: &Path) -> Result<(), String> {
        let content = self
            .tabs
            .get(idx)
            .ok_or_else(|| "No tab at requested index".to_string())?
            .content
            .clone();

        if let Err(err) = write_text_file_atomic(target_path, &content) {
            if let Some(tab) = self.tabs.get_mut(idx) {
                tab.last_error = Some(err.clone());
            }
            self.status_notice = Some(err.clone());
            return Err(err);
        }

        let canonical = target_path
            .canonicalize()
            .unwrap_or_else(|_| target_path.to_path_buf());
        if let Some(tab) = self.tabs.get_mut(idx) {
            tab.path = Some(canonical.clone());
            tab.title = title_from_path(&canonical);
            tab.saved_content = content;
            tab.dirty = false;
            tab.last_error = None;
        }
        self.refresh_explorer();
        self.status_notice = Some(format!(
            "Saved {}",
            display_path(&self.workspace_root, &canonical)
        ));
        Ok(())
    }

    /// Reload active tab from disk, discarding in-memory edits.
    pub fn reload_active_tab(&mut self) -> Result<(), String> {
        let idx = self.active_tab_index;
        let path = self
            .tabs
            .get(idx)
            .and_then(|t| t.path.clone())
            .ok_or_else(|| "Cannot reload an unsaved untitled tab".to_string())?;
        let fresh = read_text_file(&path)?;
        if let Some(tab) = self.tabs.get_mut(idx) {
            tab.content = fresh.clone();
            tab.saved_content = fresh;
            tab.dirty = false;
            tab.last_error = None;
        }
        self.status_notice = Some(format!(
            "Reloaded {}",
            display_path(&self.workspace_root, &path)
        ));
        Ok(())
    }

    /// Request closing a tab; if dirty, opens confirmation dialog instead of losing edits.
    pub fn request_close_tab(&mut self, index: usize) {
        if let Some(tab) = self.tabs.get(index) {
            if tab.dirty {
                self.pending_close_tab = Some(index);
                return;
            }
        }
        self.force_close_tab(index);
    }

    pub fn force_close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.pending_close_tab == Some(index) {
            self.pending_close_tab = None;
        }
        if self.tabs.is_empty() {
            self.active_tab_index = 0;
        } else if self.active_tab_index >= self.tabs.len() {
            self.active_tab_index = self.tabs.len() - 1;
        }
    }

    pub fn open_file_dialog(&mut self) {
        self.file_dialog = Some(FileDialogState::new(
            FileDialogKind::OpenFile,
            self.workspace_root.clone(),
            String::new(),
        ));
    }

    pub fn open_folder_dialog(&mut self) {
        self.file_dialog = Some(FileDialogState::new(
            FileDialogKind::OpenFolder,
            self.workspace_root.clone(),
            String::new(),
        ));
    }

    pub fn open_save_as_dialog(&mut self, tab_index: usize) {
        let (start_dir, initial_name) = match self.tabs.get(tab_index) {
            Some(tab) => {
                let dir = tab
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| self.workspace_root.clone());
                (dir, tab.title.clone())
            }
            None => (self.workspace_root.clone(), "untitled.rs".into()),
        };
        self.file_dialog = Some(FileDialogState::new(
            FileDialogKind::SaveAs { tab_index },
            start_dir,
            initial_name,
        ));
    }

    pub fn active_downloads_count(&self) -> usize {
        self.download_tasks
            .iter()
            .filter(|t| t.status == DownloadStatus::Running)
            .count()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop_control;

    #[test]
    fn editor_tab_open_edit_dirty_save_and_close_guard() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("hostcode-state-test-{}", nonce));
        std::fs::create_dir_all(&dir).unwrap();
        let file_path = dir.join("sample.rs");
        std::fs::write(&file_path, "fn a() {}\n").unwrap();

        let provider = desktop_control::default_provider();
        let mut state = AppState::new(provider.snapshot(), vec![file_path.clone()]);
        assert!(!state.workspace_trusted, "workspace must start untrusted");
        assert!(
            !state.layout.desktop_drawer_open,
            "desktop drawer must start closed"
        );

        let idx = state.open_file_from_disk(&file_path).unwrap();
        state.active_tab_index = idx;
        assert!(!state.active_tab().unwrap().dirty);

        // Edit content -> dirty becomes true
        if let Some(tab) = state.active_tab_mut() {
            tab.content.push_str("fn b() {}\n");
            tab.recompute_dirty();
        }
        assert!(state.active_tab().unwrap().dirty);

        // Closing dirty tab prompts confirmation instead of dropping edits
        state.request_close_tab(idx);
        assert_eq!(state.pending_close_tab, Some(idx));
        assert!(state.tabs.get(idx).is_some());

        // Save to disk clears dirty and persists bytes
        assert!(state.save_active_tab().unwrap());
        assert!(!state.active_tab().unwrap().dirty);
        assert_eq!(
            std::fs::read_to_string(&file_path).unwrap(),
            "fn a() {}\nfn b() {}\n"
        );

        // Save As to new path
        let copy_path = dir.join("nested").join("sample_copy.rs");
        state.save_tab_to_path(idx, &copy_path).unwrap();
        assert_eq!(
            std::fs::read_to_string(&copy_path).unwrap(),
            "fn a() {}\nfn b() {}\n"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
