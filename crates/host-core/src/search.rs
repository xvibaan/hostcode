//! Project-wide search (V3): grep the workspace, safely.
//!
//! Walks the explorer tree (noise dirs already skipped), reads text files
//! only (size-capped, binary sniffed), and returns path/line/column hits.
//! Snippets pass through secret redaction before they can reach a terminal
//! or a log.

use crate::explorer::{explore, ExplorerOptions};
use crate::{redact_secrets, CoreError};
use std::path::Path;

/// Files larger than this are skipped (reported in `skipped`).
pub const MAX_FILE_BYTES: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub rel_path: String,
    /// 1-based line number.
    pub line: usize,
    /// 1-based column, in chars.
    pub col: usize,
    /// The matching line, trimmed and secret-redacted.
    pub snippet: String,
}

#[derive(Debug, Default)]
pub struct SearchReport {
    pub hits: Vec<Hit>,
    pub files_searched: usize,
    pub skipped: usize,
}

/// Search every text file under `root` for the literal `query`.
pub fn search_project(root: &Path, query: &str) -> Result<SearchReport, CoreError> {
    if query.is_empty() {
        return Err(CoreError::EmptyQuery);
    }
    let mut report = SearchReport::default();
    for entry in explore(root, ExplorerOptions::default()) {
        if entry.is_dir {
            continue;
        }
        let path = root.join(&entry.rel_path);
        let Ok(meta) = std::fs::metadata(&path) else {
            report.skipped += 1;
            continue;
        };
        if meta.len() > MAX_FILE_BYTES {
            report.skipped += 1;
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            report.skipped += 1;
            continue;
        };
        // Binary sniff: a NUL byte in the first chunk means not text.
        if bytes.iter().take(1024).any(|b| *b == 0) {
            report.skipped += 1;
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        report.files_searched += 1;
        for (li, line) in text.lines().enumerate() {
            let mut from = 0usize;
            while let Some(rel) = line[from..].find(query) {
                let byte_at = from + rel;
                report.hits.push(Hit {
                    rel_path: entry.rel_path.clone(),
                    line: li + 1,
                    col: line[..byte_at].chars().count() + 1,
                    snippet: redact_secrets(line.trim()),
                });
                from = byte_at + query.len().max(1);
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hostcode-search-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn host() {}\nlet host = 1;\n").unwrap();
        std::fs::write(dir.join("notes.md"), "password=hunter2 host\n").unwrap();
        std::fs::write(dir.join("target/junk.rs"), "host host host\n").unwrap();
        std::fs::write(dir.join("blob.bin"), [0u8, 1, 2, b'h', b'o', b's', b't']).unwrap();
        dir
    }

    #[test]
    fn finds_hits_across_files_skipping_noise_and_binary() {
        let dir = fixture("basic");
        let r = search_project(&dir, "host").unwrap();
        // main.rs x2 + notes.md x1; target/ and blob.bin excluded.
        assert_eq!(r.hits.len(), 3);
        assert_eq!(r.files_searched, 2);
        assert_eq!(r.skipped, 1); // blob.bin
        assert_eq!(r.hits[0].rel_path, "src/main.rs");
        assert_eq!((r.hits[0].line, r.hits[0].col), (1, 4));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn snippets_are_secret_redacted() {
        let dir = fixture("redact");
        let r = search_project(&dir, "host").unwrap();
        let notes = r.hits.iter().find(|h| h.rel_path == "notes.md").unwrap();
        assert!(!notes.snippet.contains("hunter2"), "{}", notes.snippet);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_query_rejected() {
        let dir = fixture("empty");
        assert_eq!(search_project(&dir, "").unwrap_err(), CoreError::EmptyQuery);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
