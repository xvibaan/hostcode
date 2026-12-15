//! Multi-buffer session with tabs (V2).
//!
//! One `Session` holds every open tab; each tab owns its own `Buffer`
//! (own cursor, own undo history, own dirty flag). Opening an already-open
//! path switches to its tab instead of duplicating it. Closing a dirty tab
//! is refused unless forced — unsaved work is never dropped silently.

use crate::Buffer;
use std::path::PathBuf;

#[derive(Debug)]
pub struct Tab {
    pub path: Option<PathBuf>,
    pub buffer: Buffer,
}

impl Tab {
    pub fn title(&self) -> String {
        match &self.path {
            Some(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| p.display().to_string()),
            None => "untitled".to_string(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Session {
    tabs: Vec<Tab>,
    active: usize,
}

impl Session {
    pub fn new() -> Self {
        Session { tabs: Vec::new(), active: 0 }
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    /// Open `path` with `text`; if the path is already open, switch to that
    /// tab and return its index without touching its buffer.
    pub fn open(&mut self, path: PathBuf, text: &str) -> usize {
        if let Some(i) = self.tabs.iter().position(|t| t.path.as_ref() == Some(&path)) {
            self.active = i;
            return i;
        }
        self.tabs.push(Tab { path: Some(path), buffer: Buffer::from_text(text) });
        self.active = self.tabs.len() - 1;
        self.active
    }

    /// Open a fresh untitled tab.
    pub fn open_untitled(&mut self) -> usize {
        self.tabs.push(Tab { path: None, buffer: Buffer::new() });
        self.active = self.tabs.len() - 1;
        self.active
    }

    /// Switch to tab `index`; false if out of range.
    pub fn switch(&mut self, index: usize) -> bool {
        if index < self.tabs.len() {
            self.active = index;
            true
        } else {
            false
        }
    }

    pub fn next_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.active = (self.active + 1) % self.tabs.len();
        }
    }

    pub fn prev_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
        }
    }

    /// Close tab `index`. A dirty tab is refused (returns false) unless
    /// `force` is set, so unsaved edits cannot vanish by accident.
    pub fn close(&mut self, index: usize, force: bool) -> bool {
        if index >= self.tabs.len() {
            return false;
        }
        if self.tabs[index].buffer.is_dirty() && !force {
            return false;
        }
        self.tabs.remove(index);
        if self.active >= self.tabs.len() && self.active > 0 {
            self.active -= 1;
        }
        true
    }

    pub fn dirty_count(&self) -> usize {
        self.tabs.iter().filter(|t| t.buffer.is_dirty()).count()
    }

    /// One line per tab: `*` marks the active tab, `+` marks unsaved edits.
    pub fn tab_bar(&self) -> String {
        let mut s = String::new();
        for (i, t) in self.tabs.iter().enumerate() {
            let mark = if i == self.active { "*" } else { " " };
            let dirty = if t.buffer.is_dirty() { "+" } else { "" };
            s.push_str(&format!("{mark}[{}] {}{dirty}  ", i + 1, t.title()));
        }
        s.trim_end().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_switch_and_dedupe() {
        let mut s = Session::new();
        assert_eq!(s.open(PathBuf::from("a.rs"), "a"), 0);
        assert_eq!(s.open(PathBuf::from("b.rs"), "b"), 1);
        // Reopening a.rs switches instead of duplicating.
        assert_eq!(s.open(PathBuf::from("a.rs"), "changed on disk"), 0);
        assert_eq!(s.tab_count(), 2);
        assert_eq!(s.active_tab().unwrap().buffer.text(), "a");
        assert!(s.switch(1));
        assert!(!s.switch(9));
    }

    #[test]
    fn tabs_have_independent_buffers() {
        let mut s = Session::new();
        s.open(PathBuf::from("a.rs"), "aaa");
        s.open(PathBuf::from("b.rs"), "bbb");
        s.switch(0);
        s.active_tab_mut().unwrap().buffer.insert_text("X");
        assert_eq!(s.tabs()[0].buffer.text(), "Xaaa");
        assert_eq!(s.tabs()[1].buffer.text(), "bbb");
        assert_eq!(s.dirty_count(), 1);
    }

    #[test]
    fn dirty_close_refused_unless_forced() {
        let mut s = Session::new();
        s.open(PathBuf::from("a.rs"), "a");
        s.active_tab_mut().unwrap().buffer.insert_text("X");
        assert!(!s.close(0, false));
        assert_eq!(s.tab_count(), 1);
        assert!(s.close(0, true));
        assert_eq!(s.tab_count(), 0);
    }

    #[test]
    fn close_active_moves_to_neighbour() {
        let mut s = Session::new();
        s.open(PathBuf::from("a.rs"), "a");
        s.open(PathBuf::from("b.rs"), "b");
        s.open(PathBuf::from("c.rs"), "c");
        assert!(s.close(2, false));
        assert_eq!(s.active_index(), 1);
        s.next_tab();
        assert_eq!(s.active_index(), 0);
        s.prev_tab();
        assert_eq!(s.active_index(), 1);
    }

    #[test]
    fn tab_bar_marks_active_and_dirty() {
        let mut s = Session::new();
        s.open(PathBuf::from("src/main.rs"), "x");
        s.open_untitled();
        s.active_tab_mut().unwrap().buffer.insert_text("y");
        assert_eq!(s.tab_bar(), " [1] main.rs  *[2] untitled+");
    }
}
