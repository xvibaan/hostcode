//! V5: workbench shell — split-view layout (explorer / editor /
//! terminal / status bar) rendered as a text frame. This is the shell
//! core a graphical window will draw; today it renders in the terminal
//! with zero dependencies and no telemetry.

use crate::explorer::{explore, ExplorerOptions};
use crate::session::Session;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Explorer,
    Editor,
    Terminal,
}

impl Pane {
    pub fn name(&self) -> &'static str {
        match self {
            Pane::Explorer => "explorer",
            Pane::Editor => "editor",
            Pane::Terminal => "terminal",
        }
    }
}

/// Split-view workbench state.
#[derive(Debug)]
pub struct Workbench {
    pub root: PathBuf,
    pub session: Session,
    pub focus: Pane,
    pub show_explorer: bool,
    pub show_terminal: bool,
    pub terminal_lines: Vec<String>,
}

const TERMINAL_CAP: usize = 200;

impl Workbench {
    pub fn new(root: PathBuf) -> Workbench {
        Workbench {
            root,
            session: Session::new(),
            focus: Pane::Editor,
            show_explorer: true,
            show_terminal: true,
            terminal_lines: Vec::new(),
        }
    }

    /// Cycle focus through visible panes only.
    pub fn focus_next(&mut self) {
        let order = [Pane::Explorer, Pane::Editor, Pane::Terminal];
        let start = order.iter().position(|p| *p == self.focus).unwrap_or(1);
        for step in 1..=3 {
            let cand = order[(start + step) % 3];
            let visible = match cand {
                Pane::Explorer => self.show_explorer,
                Pane::Editor => true,
                Pane::Terminal => self.show_terminal,
            };
            if visible {
                self.focus = cand;
                return;
            }
        }
    }

    pub fn toggle_explorer(&mut self) {
        self.show_explorer = !self.show_explorer;
        if !self.show_explorer && self.focus == Pane::Explorer {
            self.focus = Pane::Editor;
        }
    }

    pub fn toggle_terminal(&mut self) {
        self.show_terminal = !self.show_terminal;
        if !self.show_terminal && self.focus == Pane::Terminal {
            self.focus = Pane::Editor;
        }
    }

    pub fn push_terminal(&mut self, line: &str) {
        for l in line.lines() {
            self.terminal_lines.push(crate::redact_secrets(l));
        }
        if self.terminal_lines.len() > TERMINAL_CAP {
            let drop = self.terminal_lines.len() - TERMINAL_CAP;
            self.terminal_lines.drain(..drop);
        }
    }

    fn explorer_lines(&self, height: usize) -> Vec<String> {
        let entries = explore(&self.root, ExplorerOptions::default());
        entries
            .iter()
            .take(height)
            .map(|e| {
                let indent = "  ".repeat(e.depth);
                let mark = if e.is_dir { "/" } else { "" };
                format!("{indent}{}{mark}", e.rel_path.rsplit('/').next().unwrap_or(&e.rel_path))
            })
            .collect()
    }

    fn editor_lines(&self, height: usize) -> Vec<String> {
        match self.session.active_tab() {
            None => vec!["(no file open — `open <file>`)".to_string()],
            Some(tab) => {
                let cursor_line = tab.buffer.cursor().line;
                let start = cursor_line.saturating_sub(height / 2);
                tab.buffer
                    .lines()
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(height)
                    .map(|(i, l)| {
                        let marker = if i == cursor_line { ">" } else { " " };
                        format!("{marker}{:>4} | {l}", i + 1)
                    })
                    .collect()
            }
        }
    }

    /// Render one frame of exactly `height` rows, each padded/truncated
    /// to `width` columns (char-safe).
    pub fn render_frame(&self, width: usize, height: usize) -> String {
        let width = width.max(20);
        let height = height.max(6);
        let term_h = if self.show_terminal { (height / 4).max(2) } else { 0 };
        let body_h = height - 2 - term_h; // tab bar + status bar
        let explorer_w = if self.show_explorer { (width / 4).clamp(12, 32) } else { 0 };
        let editor_w = width - explorer_w - if explorer_w > 0 { 1 } else { 0 };

        let mut rows: Vec<String> = Vec::new();
        // Tab bar
        let tabs = if self.session.tab_count() == 0 {
            "HostCode workbench".to_string()
        } else {
            self.session.tab_bar()
        };
        rows.push(fit(&tabs, width));

        let explorer = self.explorer_lines(body_h);
        let editor = self.editor_lines(body_h);
        for i in 0..body_h {
            let mut row = String::new();
            if explorer_w > 0 {
                let cell = explorer.get(i).map(String::as_str).unwrap_or("");
                row.push_str(&fit(cell, explorer_w));
                row.push('|');
            }
            let cell = editor.get(i).map(String::as_str).unwrap_or("");
            row.push_str(&fit(cell, editor_w));
            rows.push(fit(&row, width));
        }

        if self.show_terminal {
            let start = self.terminal_lines.len().saturating_sub(term_h);
            for i in 0..term_h {
                let cell = self
                    .terminal_lines
                    .get(start + i)
                    .map(String::as_str)
                    .unwrap_or("");
                rows.push(fit(&format!("$ {cell}"), width));
            }
        }

        // Status bar
        let dirty = self.session.dirty_count();
        let status = format!(
            " focus:{} tabs:{} unsaved:{} root:{} ",
            self.focus.name(),
            self.session.tab_count(),
            dirty,
            self.root.display()
        );
        rows.push(fit(&status, width));
        rows.join("\n")
    }
}

/// Pad or truncate to exactly `width` chars (Unicode-safe).
fn fit(s: &str, width: usize) -> String {
    let mut out: String = s.chars().take(width).collect();
    let n = out.chars().count();
    if n < width {
        out.push_str(&" ".repeat(width - n));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wb() -> Workbench {
        let mut w = Workbench::new(PathBuf::from("."));
        w.session.open(PathBuf::from("a.rs"), "fn main() {\n    println!(\"hi\");\n}");
        w
    }

    #[test]
    fn frame_shape_exact() {
        let frame = wb().render_frame(80, 24);
        let rows: Vec<&str> = frame.lines().collect();
        assert_eq!(rows.len(), 24);
        for r in rows {
            assert_eq!(r.chars().count(), 80);
        }
        assert!(frame.contains("fn main()"));
        assert!(frame.contains("focus:editor"));
    }

    #[test]
    fn focus_cycles_visible_only() {
        let mut w = wb();
        w.focus_next();
        assert_eq!(w.focus, Pane::Terminal);
        w.focus_next();
        assert_eq!(w.focus, Pane::Explorer);
        w.toggle_explorer();
        assert_eq!(w.focus, Pane::Editor);
        w.toggle_terminal();
        w.focus_next();
        assert_eq!(w.focus, Pane::Editor);
    }

    #[test]
    fn hidden_panes_give_space_to_editor() {
        let mut w = wb();
        w.toggle_explorer();
        w.toggle_terminal();
        let frame = w.render_frame(60, 12);
        assert_eq!(frame.lines().count(), 12);
        assert!(frame.contains("fn main()"));
    }

    #[test]
    fn terminal_redacts_and_caps() {
        let mut w = wb();
        w.push_terminal("api_key = sk-live-1234567890abcdef");
        assert!(!w.terminal_lines[0].contains("sk-live"));
        for i in 0..300 {
            w.push_terminal(&format!("line {i}"));
        }
        assert!(w.terminal_lines.len() <= 200);
    }

    #[test]
    fn small_frame_never_panics() {
        let frame = wb().render_frame(10, 3);
        assert!(!frame.is_empty());
    }
}
