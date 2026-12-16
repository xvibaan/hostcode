//! V26 picker + mouse geometry + render-backend honesty. Original.
//!
//! One picker state drives keyboard, mouse click and scroll, so the
//! GUI, the workbench shell and tests all agree on what is selected.
//! GPU honesty: HostCode ships no bundled GPU stack (zero
//! dependencies), so the render backend is CPU fallback unless a
//! future verified GPU path exists. Probing only reports evidence;
//! it never claims GPU rendering that did not happen.

#[derive(Debug, Clone, Default)]
pub struct Picker {
    items: Vec<String>,
    filter: String,
    /// Index into the filtered list.
    selected: usize,
    /// First visible filtered index.
    offset: usize,
    pub window: usize,
}

impl Picker {
    pub fn new(items: Vec<String>, window: usize) -> Self {
        Self { items, filter: String::new(), selected: 0, offset: 0, window: window.max(1) }
    }
    pub fn set_filter(&mut self, filter: &str) {
        self.filter = filter.to_ascii_lowercase();
        self.selected = 0;
        self.offset = 0;
    }
    pub fn filtered(&self) -> Vec<&String> {
        self.items
            .iter()
            .filter(|i| self.filter.is_empty() || i.to_ascii_lowercase().contains(&self.filter))
            .collect()
    }
    pub fn selected_item(&self) -> Option<&String> {
        self.filtered().get(self.selected).copied()
    }
    fn clamp(&mut self) {
        let n = self.filtered().len();
        if n == 0 {
            self.selected = 0;
            self.offset = 0;
            return;
        }
        self.selected = self.selected.min(n - 1);
        if self.selected < self.offset {
            self.offset = self.selected;
        }
        if self.selected >= self.offset + self.window {
            self.offset = self.selected + 1 - self.window;
        }
    }
    pub fn move_down(&mut self) {
        self.selected = self.selected.saturating_add(1);
        self.clamp();
    }
    pub fn move_up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
        self.clamp();
    }
    /// Mouse wheel: positive delta scrolls down.
    pub fn scroll(&mut self, delta: i32) {
        if delta > 0 {
            for _ in 0..delta {
                self.move_down();
            }
        } else {
            for _ in 0..(-delta) {
                self.move_up();
            }
        }
    }
    /// Mouse click on a visible row (0-based within the window).
    /// Returns the picked item, or None for a click past the list.
    pub fn click_row(&mut self, row: usize) -> Option<String> {
        let idx = self.offset + row;
        if idx >= self.filtered().len() {
            return None;
        }
        self.selected = idx;
        self.clamp();
        self.selected_item().cloned()
    }
    pub fn render(&self) -> String {
        let items = self.filtered();
        if items.is_empty() {
            return "picker: no matches\n".to_string();
        }
        let mut out = String::new();
        for (i, item) in items.iter().enumerate().skip(self.offset).take(self.window) {
            out.push_str(&format!("{} {}\n", if i == self.selected { ">" } else { " " }, item));
        }
        out
    }
}

/// Map a mouse y coordinate to a picker row. `top` is the y of the
/// first row, `row_h` the row height in pixels.
pub fn row_at(y: i32, top: i32, row_h: i32) -> Option<usize> {
    if row_h <= 0 || y < top {
        return None;
    }
    Some(((y - top) / row_h) as usize)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderBackend {
    /// What actually draws today.
    CpuFallback { reason: String },
    /// Evidence a GPU might exist; rendering still CPU until a real
    /// GPU path is built and verified on hardware.
    GpuCandidate { evidence: String },
}

impl RenderBackend {
    pub fn label(&self) -> String {
        match self {
            Self::CpuFallback { reason } => format!("render: CPU fallback ({reason})"),
            Self::GpuCandidate { evidence } => {
                format!("render: CPU fallback (GPU candidate only: {evidence}; GPU path not built/verified)")
            }
        }
    }
}

/// Pure decision from probe evidence, so tests need no hardware.
/// Linux wrapper kept for compatibility.
pub fn decide_backend(gpu_opt_in: bool, dri_present: bool, display_present: bool) -> RenderBackend {
    decide_backend_for_os("linux", gpu_opt_in, dri_present, display_present)
}

/// Platform-aware decision: /dev/dri is Linux evidence only; on
/// Windows/macOS the honest reason is that no GPU path is built,
/// not a missing Linux device node.
pub fn decide_backend_for_os(
    os: &str,
    gpu_opt_in: bool,
    dri_present: bool,
    display_present: bool,
) -> RenderBackend {
    if !display_present {
        return RenderBackend::CpuFallback { reason: "no display".into() };
    }
    if os != "linux" {
        return RenderBackend::CpuFallback {
            reason: format!("no GPU render path built for {os} yet"),
        };
    }
    if gpu_opt_in && dri_present {
        return RenderBackend::GpuCandidate { evidence: "/dev/dri present, HOSTCODE_GPU=1".into() };
    }
    RenderBackend::CpuFallback {
        reason: if dri_present {
            "GPU not opted in (HOSTCODE_GPU unset)".into()
        } else {
            "no /dev/dri GPU device found".into()
        },
    }
}

/// Probe the real machine. Evidence only; see module honesty note.
pub fn probe_backend() -> RenderBackend {
    let opt_in = std::env::var("HOSTCODE_GPU").map(|v| v == "1").unwrap_or(false);
    let dri = std::path::Path::new("/dev/dri").exists();
    let display = std::env::var_os("DISPLAY").is_some()
        || std::env::var_os("WAYLAND_DISPLAY").is_some()
        || cfg!(windows)
        || cfg!(target_os = "macos");
    decide_backend_for_os(std::env::consts::OS, opt_in, dri, display)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker() -> Picker {
        Picker::new(
            vec!["openai-api".into(), "gemini-api".into(), "ollama-local".into(), "host-inbuilt".into()],
            2,
        )
    }

    #[test]
    fn keyboard_moves_and_window_follows() {
        let mut p = picker();
        assert_eq!(p.selected_item().unwrap(), "openai-api");
        p.move_down();
        p.move_down();
        assert_eq!(p.selected_item().unwrap(), "ollama-local");
        assert!(p.render().contains("> ollama-local"));
        p.move_up();
        assert_eq!(p.selected_item().unwrap(), "gemini-api");
        for _ in 0..10 {
            p.move_down();
        }
        assert_eq!(p.selected_item().unwrap(), "host-inbuilt"); // clamped
    }

    #[test]
    fn filter_narrows_and_resets() {
        let mut p = picker();
        p.move_down();
        p.set_filter("API");
        assert_eq!(p.filtered().len(), 2);
        assert_eq!(p.selected_item().unwrap(), "openai-api");
        p.set_filter("zzz");
        assert!(p.selected_item().is_none());
        assert!(p.render().contains("no matches"));
    }

    #[test]
    fn mouse_click_and_scroll_select() {
        let mut p = picker();
        assert_eq!(p.click_row(1).unwrap(), "gemini-api");
        assert!(p.click_row(99).is_none());
        p.scroll(2);
        assert_eq!(p.selected_item().unwrap(), "host-inbuilt");
        p.scroll(-1);
        assert_eq!(p.selected_item().unwrap(), "ollama-local");
    }

    #[test]
    fn row_geometry() {
        assert_eq!(row_at(14, 14, 16), Some(0));
        assert_eq!(row_at(45, 14, 16), Some(1));
        assert_eq!(row_at(5, 14, 16), None);
        assert_eq!(row_at(50, 14, 0), None);
    }

    #[test]
    fn backend_never_claims_gpu_rendering() {
        assert!(decide_backend(true, true, true).label().contains("CPU fallback"));
        assert!(decide_backend(true, true, true).label().contains("not built/verified"));
        assert!(decide_backend(false, false, false).label().contains("no display"));
        assert!(decide_backend(false, true, true).label().contains("not opted in"));
        // Windows/macOS must not blame a missing Linux /dev/dri node.
        for os in ["windows", "macos"] {
            let l = decide_backend_for_os(os, true, false, true).label();
            assert!(l.contains("CPU fallback") && l.contains(os), "{l}");
            assert!(!l.contains("/dev/dri"), "{l}");
        }
    }
}
