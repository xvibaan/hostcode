//! HostCode core — original clean-room editor engine by ViBAAN.
//!
//! V1: line-based text buffer, undo/redo, find/replace, fail-closed
//! workspace trust, path-traversal guards, secret redaction.
//! V2: file explorer, multi-buffer tab sessions, config, themes.
//! V3: syntax highlighting, trust-gated integrated terminal, project search.
//! V4: LSP client (diagnostics, hover, definition, completion), trust-gated.
//! V5: workbench shell (split views) + extension API with trust gates.
//! V6: native graphical window (original zero-dependency X11 client).
//! V7: command palette (fuzzy) + git status (trust-gated).
//! No third-party dependencies.

pub mod config;
pub mod explorer;
pub mod extension;
pub mod git;
pub mod gui;
pub mod palette;
pub mod highlight;
pub mod lsp;
pub mod search;
pub mod session;
pub mod terminal;
pub mod theme;
pub mod workbench;
pub mod diff;
pub mod picker;
pub mod plugins;
pub mod mission;

use std::fmt;
use std::path::{Component, Path, PathBuf};

/// Errors returned by the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// A path tried to escape the workspace root.
    PathEscapesWorkspace(String),
    /// An action needs a trusted workspace, but trust was not granted.
    WorkspaceUntrusted,
    /// A search query was empty.
    EmptyQuery,
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::PathEscapesWorkspace(p) => write!(f, "path escapes workspace: {p}"),
            CoreError::WorkspaceUntrusted => {
                write!(f, "workspace is not trusted; action blocked (fail-closed)")
            }
            CoreError::EmptyQuery => write!(f, "search query is empty"),
        }
    }
}

impl std::error::Error for CoreError {}

/// Cursor position. `col` counts Unicode scalar values (chars), not bytes,
/// so multi-byte text never splits a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cursor {
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone)]
struct Snapshot {
    lines: Vec<String>,
    cursor: Cursor,
}

const UNDO_LIMIT: usize = 200;

/// A text buffer: the document being edited.
#[derive(Debug, Clone)]
pub struct Buffer {
    lines: Vec<String>,
    cursor: Cursor,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    dirty: bool,
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

impl Buffer {
    pub fn new() -> Self {
        Buffer {
            lines: vec![String::new()],
            cursor: Cursor::default(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            dirty: false,
        }
    }

    pub fn from_text(text: &str) -> Self {
        let normalized = text.replace("\r\n", "\n");
        let mut lines: Vec<String> = normalized.split('\n').map(str::to_string).collect();
        if lines.is_empty() {
            lines.push(String::new());
        }
        Buffer {
            lines,
            cursor: Cursor::default(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            dirty: false,
        }
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    /// (lines, words, chars)
    pub fn stats(&self) -> (usize, usize, usize) {
        let words = self
            .lines
            .iter()
            .map(|l| l.split_whitespace().count())
            .sum();
        let chars = self.lines.iter().map(|l| l.chars().count()).sum();
        (self.lines.len(), words, chars)
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            lines: self.lines.clone(),
            cursor: self.cursor,
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.snapshot());
        if self.undo_stack.len() > UNDO_LIMIT {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn clamp_cursor(&mut self) {
        if self.cursor.line >= self.lines.len() {
            self.cursor.line = self.lines.len() - 1;
        }
        let max_col = self.lines[self.cursor.line].chars().count();
        if self.cursor.col > max_col {
            self.cursor.col = max_col;
        }
    }

    fn byte_index(line: &str, col_chars: usize) -> usize {
        line.char_indices()
            .nth(col_chars)
            .map(|(i, _)| i)
            .unwrap_or_else(|| line.len())
    }

    /// Insert text at the cursor. Newlines split lines.
    pub fn insert_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.push_undo();
        self.insert_text_no_undo(text);
        self.dirty = true;
    }

    fn insert_text_no_undo(&mut self, text: &str) {
        for ch in text.chars() {
            if ch == '\n' {
                let line = self.lines[self.cursor.line].clone();
                let at = Self::byte_index(&line, self.cursor.col);
                let (head, tail) = line.split_at(at);
                let head = head.to_string();
                let tail = tail.to_string();
                self.lines[self.cursor.line] = head;
                self.lines.insert(self.cursor.line + 1, tail);
                self.cursor.line += 1;
                self.cursor.col = 0;
            } else if ch != '\r' {
                let at = Self::byte_index(&self.lines[self.cursor.line], self.cursor.col);
                self.lines[self.cursor.line].insert(at, ch);
                self.cursor.col += 1;
            }
        }
    }

    pub fn insert_char(&mut self, ch: char) {
        let mut buf = [0u8; 4];
        self.insert_text(ch.encode_utf8(&mut buf));
    }

    /// Delete the character before the cursor, joining lines at column 0.
    pub fn backspace(&mut self) -> bool {
        if self.cursor.line == 0 && self.cursor.col == 0 {
            return false;
        }
        self.push_undo();
        if self.cursor.col == 0 {
            let tail = self.lines.remove(self.cursor.line);
            self.cursor.line -= 1;
            self.cursor.col = self.lines[self.cursor.line].chars().count();
            self.lines[self.cursor.line].push_str(&tail);
        } else {
            let line = &self.lines[self.cursor.line];
            let start = Self::byte_index(line, self.cursor.col - 1);
            let end = Self::byte_index(line, self.cursor.col);
            self.lines[self.cursor.line].replace_range(start..end, "");
            self.cursor.col -= 1;
        }
        self.dirty = true;
        true
    }

    /// Delete the character at the cursor, joining the next line at EOL.
    pub fn delete_forward(&mut self) -> bool {
        let line_len = self.lines[self.cursor.line].chars().count();
        if self.cursor.col >= line_len && self.cursor.line + 1 >= self.lines.len() {
            return false;
        }
        self.push_undo();
        if self.cursor.col >= line_len {
            let tail = self.lines.remove(self.cursor.line + 1);
            self.lines[self.cursor.line].push_str(&tail);
        } else {
            let line = &self.lines[self.cursor.line];
            let start = Self::byte_index(line, self.cursor.col);
            let end = Self::byte_index(line, self.cursor.col + 1);
            self.lines[self.cursor.line].replace_range(start..end, "");
        }
        self.dirty = true;
        true
    }

    pub fn move_left(&mut self) {
        if self.cursor.col > 0 {
            self.cursor.col -= 1;
        } else if self.cursor.line > 0 {
            self.cursor.line -= 1;
            self.cursor.col = self.lines[self.cursor.line].chars().count();
        }
    }

    pub fn move_right(&mut self) {
        let line_len = self.lines[self.cursor.line].chars().count();
        if self.cursor.col < line_len {
            self.cursor.col += 1;
        } else if self.cursor.line + 1 < self.lines.len() {
            self.cursor.line += 1;
            self.cursor.col = 0;
        }
    }

    pub fn move_up(&mut self) {
        if self.cursor.line > 0 {
            self.cursor.line -= 1;
            self.clamp_cursor();
        }
    }

    pub fn move_down(&mut self) {
        if self.cursor.line + 1 < self.lines.len() {
            self.cursor.line += 1;
            self.clamp_cursor();
        }
    }

    pub fn move_home(&mut self) {
        self.cursor.col = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor.col = self.lines[self.cursor.line].chars().count();
    }

    pub fn goto(&mut self, line: usize, col: usize) {
        self.cursor = Cursor { line, col };
        self.clamp_cursor();
    }

    pub fn undo(&mut self) -> bool {
        match self.undo_stack.pop() {
            Some(snap) => {
                self.redo_stack.push(self.snapshot());
                self.lines = snap.lines;
                self.cursor = snap.cursor;
                self.dirty = true;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo_stack.pop() {
            Some(snap) => {
                self.undo_stack.push(self.snapshot());
                self.lines = snap.lines;
                self.cursor = snap.cursor;
                self.dirty = true;
                true
            }
            None => false,
        }
    }

    /// All (line, col-in-chars) positions where `query` occurs.
    pub fn find_all(&self, query: &str) -> Result<Vec<(usize, usize)>, CoreError> {
        if query.is_empty() {
            return Err(CoreError::EmptyQuery);
        }
        let mut hits = Vec::new();
        for (li, line) in self.lines.iter().enumerate() {
            let mut from = 0usize;
            while let Some(rel) = line[from..].find(query) {
                let byte_at = from + rel;
                let col = line[..byte_at].chars().count();
                hits.push((li, col));
                from = byte_at + query.len().max(1);
            }
        }
        Ok(hits)
    }

    /// Replace every occurrence; returns how many were replaced.
    pub fn replace_all(&mut self, query: &str, replacement: &str) -> Result<usize, CoreError> {
        let hits = self.find_all(query)?.len();
        if hits == 0 {
            return Ok(0);
        }
        self.push_undo();
        for line in self.lines.iter_mut() {
            *line = line.replace(query, replacement);
        }
        self.clamp_cursor();
        self.dirty = true;
        Ok(hits)
    }
}

/// Workspace trust is fail-closed: a fresh workspace is untrusted, and
/// execution-style actions stay blocked until the user grants trust.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    Untrusted,
    Trusted,
}

#[derive(Debug, Clone)]
pub struct Workspace {
    root: PathBuf,
    trust: Trust,
}

impl Workspace {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Workspace {
            root: root.into(),
            trust: Trust::Untrusted,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn trust(&self) -> Trust {
        self.trust
    }

    pub fn grant_trust(&mut self) {
        self.trust = Trust::Trusted;
    }

    pub fn revoke_trust(&mut self) {
        self.trust = Trust::Untrusted;
    }

    /// Gate for running tasks/terminals/extensions inside the workspace.
    pub fn require_trusted(&self) -> Result<(), CoreError> {
        match self.trust {
            Trust::Trusted => Ok(()),
            Trust::Untrusted => Err(CoreError::WorkspaceUntrusted),
        }
    }

    /// Resolve a workspace-relative path, rejecting absolute paths and any
    /// `..` escape. The result is always inside the root.
    pub fn resolve(&self, rel: &Path) -> Result<PathBuf, CoreError> {
        if rel.is_absolute() {
            return Err(CoreError::PathEscapesWorkspace(rel.display().to_string()));
        }
        let mut out = self.root.clone();
        for comp in rel.components() {
            match comp {
                Component::Normal(part) => out.push(part),
                Component::CurDir => {}
                _ => {
                    return Err(CoreError::PathEscapesWorkspace(
                        rel.display().to_string(),
                    ))
                }
            }
        }
        Ok(out)
    }
}

const SECRET_KEYS: [&str; 8] = [
    "password",
    "passwd",
    "api_key",
    "apikey",
    "secret",
    "token",
    "authorization",
    "private_key",
];

/// Redact common secret shapes from text before it reaches logs or reports:
/// `key=value` / `key: value` pairs, `Bearer <token>`, and well-known token
/// prefixes. Best-effort defence in depth, not a guarantee.
pub fn redact_secrets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut redact_next = false;
    for token in input.split_inclusive(|c: char| c.is_whitespace()) {
        let trimmed = token.trim_end();
        let suffix = &token[trimmed.len()..];
        if redact_next && !trimmed.is_empty() {
            out.push_str("[REDACTED]");
            out.push_str(suffix);
            redact_next = false;
            continue;
        }
        // "Bearer <token>" and "api_key: <value>" shapes span two tokens.
        let lower = trimmed.to_ascii_lowercase();
        let key_part = lower.trim_end_matches(':').trim_matches(|c| c == '"' || c == '\'');
        if lower == "bearer" || (lower.ends_with(':') && SECRET_KEYS.contains(&key_part)) {
            redact_next = true;
        }
        out.push_str(&redact_token(token));
    }
    out
}

fn redact_token(token: &str) -> String {
    let trimmed = token.trim_end();
    let suffix = &token[trimmed.len()..];

    // Bearer <value> is handled by the caller shape "Bearer" + next token;
    // here we catch key=value / key: value inside one token.
    for sep in ['=', ':'] {
        if let Some(at) = trimmed.find(sep) {
            let key = trimmed[..at].trim().to_ascii_lowercase();
            let key = key.trim_matches(|c| c == '"' || c == '\'');
            if SECRET_KEYS.contains(&key) && at + 1 < trimmed.len() {
                return format!("{}{sep}[REDACTED]{suffix}", &trimmed[..at]);
            }
        }
    }
    for prefix in ["sk-", "ghp_", "gho_", "github_pat_", "AKIA", "xoxb-", "xoxp-"] {
        if trimmed.starts_with(prefix) && trimmed.len() > prefix.len() + 4 {
            return format!("[REDACTED]{suffix}");
        }
    }
    token.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_text_roundtrip() {
        let mut b = Buffer::new();
        b.insert_text("hello\nworld");
        assert_eq!(b.text(), "hello\nworld");
        assert_eq!(b.line_count(), 2);
        assert_eq!(b.cursor(), Cursor { line: 1, col: 5 });
        assert!(b.is_dirty());
    }

    #[test]
    fn from_text_normalizes_crlf() {
        let b = Buffer::from_text("a\r\nb\r\n");
        assert_eq!(b.text(), "a\nb\n");
        assert!(!b.is_dirty());
    }

    #[test]
    fn insert_mid_line_and_unicode() {
        let mut b = Buffer::from_text("héllo");
        b.goto(0, 1);
        b.insert_char('X');
        assert_eq!(b.text(), "hXéllo");
        b.backspace();
        assert_eq!(b.text(), "héllo");
    }

    #[test]
    fn backspace_joins_lines() {
        let mut b = Buffer::from_text("ab\ncd");
        b.goto(1, 0);
        assert!(b.backspace());
        assert_eq!(b.text(), "abcd");
        assert_eq!(b.cursor(), Cursor { line: 0, col: 2 });
    }

    #[test]
    fn backspace_at_start_is_noop() {
        let mut b = Buffer::from_text("ab");
        assert!(!b.backspace());
        assert_eq!(b.text(), "ab");
    }

    #[test]
    fn delete_forward_joins_next_line() {
        let mut b = Buffer::from_text("ab\ncd");
        b.goto(0, 2);
        assert!(b.delete_forward());
        assert_eq!(b.text(), "abcd");
    }

    #[test]
    fn cursor_wraps_lines() {
        let mut b = Buffer::from_text("ab\nc");
        b.goto(0, 2);
        b.move_right();
        assert_eq!(b.cursor(), Cursor { line: 1, col: 0 });
        b.move_left();
        assert_eq!(b.cursor(), Cursor { line: 0, col: 2 });
        b.move_down();
        assert_eq!(b.cursor(), Cursor { line: 1, col: 1 });
    }

    #[test]
    fn undo_redo() {
        let mut b = Buffer::new();
        b.insert_text("one");
        b.insert_text(" two");
        assert!(b.undo());
        assert_eq!(b.text(), "one");
        assert!(b.redo());
        assert_eq!(b.text(), "one two");
        assert!(b.undo());
        assert!(b.undo());
        assert_eq!(b.text(), "");
        assert!(!b.undo());
    }

    #[test]
    fn new_edit_clears_redo() {
        let mut b = Buffer::new();
        b.insert_text("a");
        b.undo();
        b.insert_text("b");
        assert!(!b.redo());
        assert_eq!(b.text(), "b");
    }

    #[test]
    fn find_all_positions() {
        let b = Buffer::from_text("foo bar foo\nfoo");
        assert_eq!(
            b.find_all("foo").unwrap(),
            vec![(0, 0), (0, 8), (1, 0)]
        );
        assert_eq!(b.find_all("").unwrap_err(), CoreError::EmptyQuery);
    }

    #[test]
    fn replace_all_counts_and_undoes() {
        let mut b = Buffer::from_text("a a a");
        assert_eq!(b.replace_all("a", "bb").unwrap(), 3);
        assert_eq!(b.text(), "bb bb bb");
        b.undo();
        assert_eq!(b.text(), "a a a");
    }

    #[test]
    fn stats_counts() {
        let b = Buffer::from_text("hello world\nagain");
        assert_eq!(b.stats(), (2, 3, 16));
    }

    #[test]
    fn workspace_fail_closed_by_default() {
        let mut ws = Workspace::new("/tmp/proj");
        assert_eq!(ws.trust(), Trust::Untrusted);
        assert_eq!(ws.require_trusted(), Err(CoreError::WorkspaceUntrusted));
        ws.grant_trust();
        assert!(ws.require_trusted().is_ok());
        ws.revoke_trust();
        assert!(ws.require_trusted().is_err());
    }

    #[test]
    fn workspace_resolve_blocks_escape() {
        let ws = Workspace::new("/tmp/proj");
        assert_eq!(
            ws.resolve(Path::new("src/main.rs")).unwrap(),
            PathBuf::from("/tmp/proj/src/main.rs")
        );
        assert!(ws.resolve(Path::new("../secret")).is_err());
        assert!(ws.resolve(Path::new("a/../../secret")).is_err());
        assert!(ws.resolve(Path::new("/etc/passwd")).is_err());
    }

    #[test]
    fn redacts_key_values_and_tokens() {
        let s = redact_secrets("password=hunter2 api_key: abc123 normal=text");
        assert!(!s.contains("hunter2"));
        assert!(!s.contains("abc123"));
        assert!(s.contains("normal=text"));
        let s2 = redact_secrets("key sk-1234567890abcdef and ghp_1234567890");
        assert!(!s2.contains("sk-1234"));
        assert!(!s2.contains("ghp_1234"));
    }
}
