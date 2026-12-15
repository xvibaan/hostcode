//! File explorer (V2): deterministic workspace tree listing.
//!
//! Skips VCS/build noise (`.git`, `target`, `node_modules`), never follows
//! symlinks out of the tree, and caps depth/entry count so a huge folder
//! cannot hang the editor.

use std::path::{Path, PathBuf};

/// Directories never shown by default: version control and build output.
pub const IGNORED_DIRS: [&str; 6] = [".git", "target", "node_modules", ".hg", ".svn", "__pycache__"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Path relative to the explored root, `/`-separated.
    pub rel_path: String,
    pub is_dir: bool,
    pub depth: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct ExplorerOptions {
    pub max_depth: usize,
    pub max_entries: usize,
    pub show_hidden: bool,
}

impl Default for ExplorerOptions {
    fn default() -> Self {
        ExplorerOptions { max_depth: 8, max_entries: 5_000, show_hidden: false }
    }
}

/// List `root` as a sorted tree (directories first at each level).
/// Unreadable directories are skipped, not fatal.
pub fn explore(root: &Path, opts: ExplorerOptions) -> Vec<Entry> {
    let mut out = Vec::new();
    walk(root, root, 0, &opts, &mut out);
    out
}

fn walk(root: &Path, dir: &Path, depth: usize, opts: &ExplorerOptions, out: &mut Vec<Entry>) {
    if depth > opts.max_depth || out.len() >= opts.max_entries {
        return;
    }
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut items: Vec<(String, PathBuf, bool)> = Vec::new();
    for item in read.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if !opts.show_hidden && name.starts_with('.') {
            continue;
        }
        // file_type does not follow symlinks: a symlinked dir is listed as a
        // leaf, never descended into (no escaping the workspace tree).
        let Ok(ft) = item.file_type() else { continue };
        let is_dir = ft.is_dir();
        if is_dir && IGNORED_DIRS.contains(&name.as_str()) {
            continue;
        }
        items.push((name, item.path(), is_dir));
    }
    items.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    for (_, path, is_dir) in items {
        if out.len() >= opts.max_entries {
            return;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push(Entry { rel_path: rel, is_dir, depth });
        if is_dir {
            walk(root, &path, depth + 1, opts, out);
        }
    }
}

/// Render entries as an indented tree, directories with a trailing `/`.
pub fn render_tree(entries: &[Entry]) -> String {
    let mut s = String::new();
    for e in entries {
        for _ in 0..e.depth {
            s.push_str("  ");
        }
        let name = e.rel_path.rsplit('/').next().unwrap_or(&e.rel_path);
        s.push_str(name);
        if e.is_dir {
            s.push('/');
        }
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hostcode-explorer-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join("README.md"), "hi").unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}").unwrap();
        std::fs::write(dir.join(".git/config"), "x").unwrap();
        std::fs::write(dir.join(".hidden"), "x").unwrap();
        dir
    }

    #[test]
    fn lists_tree_skipping_noise_and_hidden() {
        let dir = fixture("basic");
        let entries = explore(&dir, ExplorerOptions::default());
        let paths: Vec<&str> = entries.iter().map(|e| e.rel_path.as_str()).collect();
        assert_eq!(paths, vec!["src", "src/main.rs", "README.md"]);
        assert!(entries[0].is_dir && entries[1].depth == 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn show_hidden_includes_dotfiles_but_not_ignored_dirs() {
        let dir = fixture("hidden");
        let opts = ExplorerOptions { show_hidden: true, ..Default::default() };
        let paths: Vec<String> = explore(&dir, opts).iter().map(|e| e.rel_path.clone()).collect();
        assert!(paths.contains(&".hidden".to_string()));
        assert!(!paths.iter().any(|p| p.starts_with(".git")));
        assert!(!paths.iter().any(|p| p.starts_with("target")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn depth_and_entry_caps_hold() {
        let dir = fixture("caps");
        let opts = ExplorerOptions { max_depth: 0, max_entries: 1, show_hidden: false };
        let entries = explore(&dir, opts);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].depth, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn render_tree_indents() {
        let entries = vec![
            Entry { rel_path: "src".into(), is_dir: true, depth: 0 },
            Entry { rel_path: "src/main.rs".into(), is_dir: false, depth: 1 },
        ];
        assert_eq!(render_tree(&entries), "src/\n  main.rs\n");
    }
}
