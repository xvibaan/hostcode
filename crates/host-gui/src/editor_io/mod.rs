//! Cross-platform file I/O for the HostCode GUI editor.
//!
//! Supports opening text files with size/UTF-8 validation, atomic disk saves
//! (write temp file in the same directory then rename), Save As to arbitrary
//! cross-platform paths, and directory listing for the in-app file browser.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Safety limit for opening files into the interactive text buffer (4 MiB).
pub const MAX_EDITOR_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntryItem {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size_bytes: Option<u64>,
}

/// Resolve a user-typed path string against `workspace_root`.
/// Handles both absolute paths (Unix `/...`, Windows `C:\...` or `\\...`)
/// and relative paths cleanly across platforms.
pub fn resolve_user_path(workspace_root: &Path, raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    let candidate = PathBuf::from(trimmed);
    if candidate.is_absolute() {
        candidate
    } else {
        workspace_root.join(candidate)
    }
}

/// Format a path for display: relative to `workspace_root` when inside it,
/// otherwise the full path with normalized forward slashes for consistent UI.
pub fn display_path(workspace_root: &Path, path: &Path) -> String {
    if let Ok(rel) = path.strip_prefix(workspace_root) {
        let s = rel.to_string_lossy().replace('\\', "/");
        if !s.is_empty() {
            return s;
        }
    }
    path.to_string_lossy().to_string()
}

/// Extract a clean tab title from a path.
pub fn title_from_path(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

/// Read a UTF-8 text file from disk with size and type checks.
/// Normalizes `\r\n` to `\n` for consistent cross-platform editing.
pub fn read_text_file(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path)
        .map_err(|e| format!("Cannot access '{}': {}", path.display(), e))?;
    if meta.is_dir() {
        return Err(format!("'{}' is a directory, not a file", path.display()));
    }
    if meta.len() > MAX_EDITOR_FILE_BYTES {
        return Err(format!(
            "'{}' is too large ({} bytes; limit is {} bytes)",
            path.display(),
            meta.len(),
            MAX_EDITOR_FILE_BYTES
        ));
    }
    let bytes = fs::read(path)
        .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("'{}' is not valid UTF-8 text (binary file)", path.display()))?;
    Ok(text.replace("\r\n", "\n"))
}

/// Atomically write `content` to `path` by creating parent directories if needed,
/// writing to a sibling temporary file, syncing, and renaming into place.
pub fn write_text_file_atomic(path: &Path, content: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    fs::create_dir_all(parent)
        .map_err(|e| format!("Failed to create directory '{}': {}", parent.display(), e))?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("buffer");

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = parent.join(format!(
        ".{}.hostcode-tmp-{}-{}",
        file_name,
        std::process::id(),
        nonce
    ));

    let write_result = (|| -> Result<(), std::io::Error> {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(content.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();

    if let Err(e) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to write '{}': {}", path.display(), e));
    }

    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        // On Windows, fs::rename may fail if destination already exists on some filesystems.
        // Fall back to direct write while cleaning up the temp file.
        let fallback = fs::write(path, content.as_bytes());
        let _ = fs::remove_file(&tmp_path);
        if let Err(write_err) = fallback {
            return Err(format!(
                "Failed to save '{}': {} (fallback: {})",
                path.display(),
                rename_err,
                write_err
            ));
        }
    }

    Ok(())
}

/// List direct entries in `dir`, sorted with directories first and then alphabetically.
pub fn list_directory_entries(dir: &Path, show_hidden: bool) -> Result<Vec<DirEntryItem>, String> {
    let read = fs::read_dir(dir)
        .map_err(|e| format!("Cannot open folder '{}': {}", dir.display(), e))?;

    let mut entries = Vec::new();
    for item in read.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let path = item.path();
        let Ok(meta) = item.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        entries.push(DirEntryItem {
            name,
            path,
            is_dir,
            size_bytes: if is_dir { None } else { Some(meta.len()) },
        });
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_workspace(tag: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "hostcode-gui-editor-io-{}-{}-{}",
            tag,
            std::process::id(),
            nonce
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn open_edit_atomic_save_and_save_as_roundtrip() {
        let dir = temp_workspace("roundtrip");
        let file_a = dir.join("src").join("hello.rs");
        write_text_file_atomic(&file_a, "fn main() {\r\n    println!(\"hi\");\r\n}\r\n").unwrap();

        let loaded = read_text_file(&file_a).unwrap();
        assert_eq!(loaded, "fn main() {\n    println!(\"hi\");\n}\n");

        let file_b = dir.join("nested").join("copy.rs");
        write_text_file_atomic(&file_b, &format!("{loaded}// saved-as\n")).unwrap();
        let reloaded = read_text_file(&file_b).unwrap();
        assert!(reloaded.contains("// saved-as"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_errors_on_missing_directory_and_binary() {
        let dir = temp_workspace("errors");
        assert!(read_text_file(&dir.join("does-not-exist.rs")).is_err());
        assert!(read_text_file(&dir).is_err());

        let bin_path = dir.join("blob.bin");
        fs::write(&bin_path, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        let err = read_text_file(&bin_path).unwrap_err();
        assert!(err.contains("UTF-8"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_and_display_paths_cross_platform() {
        let dir = temp_workspace("paths");
        let rel = resolve_user_path(&dir, "sub/file.txt");
        assert_eq!(rel, dir.join("sub/file.txt"));
        assert_eq!(display_path(&dir, &rel), "sub/file.txt");
        assert_eq!(title_from_path(&rel), "file.txt");

        let abs = resolve_user_path(&dir, &dir.to_string_lossy());
        assert_eq!(abs, dir);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_directory_sorts_dirs_first() {
        let dir = temp_workspace("list");
        fs::create_dir_all(dir.join("z_dir")).unwrap();
        fs::write(dir.join("a_file.txt"), "hello").unwrap();
        fs::write(dir.join(".hidden"), "secret").unwrap();

        let items = list_directory_entries(&dir, false).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items[0].is_dir);
        assert_eq!(items[0].name, "z_dir");
        assert_eq!(items[1].name, "a_file.txt");

        let _ = fs::remove_dir_all(&dir);
    }
}
