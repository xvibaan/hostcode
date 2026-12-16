//! V7: git integration — status at a glance, fail-closed.
//!
//! Parses `git status --porcelain=v1 --branch` into branch + per-file
//! states with staged/unstaged/untracked counts. Running git is an
//! execution-style action, so it goes through the V1 workspace trust
//! gate and the V3 no-shell runner; output is secret-redacted.

use crate::terminal::run_in_workspace;
use crate::{CoreError, Workspace};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitEntry {
    /// Index (staged) status letter, e.g. 'M', 'A', '?' for untracked.
    pub index: char,
    /// Worktree (unstaged) status letter.
    pub worktree: char,
    pub path: String,
    /// Original path for renames/copies.
    pub orig_path: Option<String>,
}

impl GitEntry {
    pub fn is_untracked(&self) -> bool {
        self.index == '?' && self.worktree == '?'
    }
    pub fn is_staged(&self) -> bool {
        !self.is_untracked() && self.index != ' ' && self.index != '!'
    }
    pub fn is_unstaged(&self) -> bool {
        !self.is_untracked() && self.worktree != ' ' && self.worktree != '!'
    }
    pub fn label(&self) -> &'static str {
        if self.is_untracked() {
            "untracked"
        } else if self.index == 'U' || self.worktree == 'U' {
            "conflict"
        } else if self.is_staged() && self.is_unstaged() {
            "staged+modified"
        } else if self.is_staged() {
            "staged"
        } else {
            "modified"
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GitStatus {
    pub branch: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub entries: Vec<GitEntry>,
}

impl GitStatus {
    pub fn staged_count(&self) -> usize {
        self.entries.iter().filter(|e| e.is_staged()).count()
    }
    pub fn unstaged_count(&self) -> usize {
        self.entries.iter().filter(|e| e.is_unstaged()).count()
    }
    pub fn untracked_count(&self) -> usize {
        self.entries.iter().filter(|e| e.is_untracked()).count()
    }
    pub fn is_clean(&self) -> bool {
        self.entries.is_empty()
    }
    /// One-line summary for the status bar.
    pub fn summary(&self) -> String {
        let branch = self.branch.as_deref().unwrap_or("(no branch)");
        if self.is_clean() {
            format!("git:{branch} clean")
        } else {
            format!(
                "git:{branch} staged:{} modified:{} untracked:{}",
                self.staged_count(),
                self.unstaged_count(),
                self.untracked_count()
            )
        }
    }
}

/// Parse `git status --porcelain=v1 --branch` output.
pub fn parse_status(text: &str) -> GitStatus {
    let mut status = GitStatus::default();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            // "main...origin/main [ahead 1, behind 2]" | "main" | "HEAD (no branch)"
            let head = rest.split("...").next().unwrap_or(rest).trim();
            let head = head.split(" [").next().unwrap_or(head).trim();
            let head = head.strip_prefix("No commits yet on ").unwrap_or(head);
            if !head.is_empty() && head != "HEAD (no branch)" {
                status.branch = Some(head.to_string());
            }
            for part in rest.split(['[', ',', ']']) {
                let part = part.trim();
                if let Some(n) = part.strip_prefix("ahead ") {
                    status.ahead = n.trim().parse().unwrap_or(0);
                }
                if let Some(n) = part.strip_prefix("behind ") {
                    status.behind = n.trim().parse().unwrap_or(0);
                }
            }
            continue;
        }
        let mut chars = line.chars();
        let (Some(index), Some(worktree)) = (chars.next(), chars.next()) else {
            continue;
        };
        let rest = chars.as_str();
        let Some(path_part) = rest.strip_prefix(' ') else {
            continue;
        };
        let (orig_path, path) = match path_part.split_once(" -> ") {
            Some((orig, new)) => (Some(unquote(orig)), unquote(new)),
            None => (None, unquote(path_part)),
        };
        status.entries.push(GitEntry {
            index,
            worktree,
            path: crate::redact_secrets(&path),
            orig_path,
        });
    }
    status
}

fn unquote(p: &str) -> String {
    let p = p.trim();
    if p.len() >= 2 && p.starts_with('"') && p.ends_with('"') {
        p[1..p.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\")
    } else {
        p.to_string()
    }
}

/// Run git status in the workspace. Fail-closed without trust.
pub fn git_status(ws: &Workspace) -> Result<GitStatus, CoreError> {
    let out = run_in_workspace(ws, "git", &["status", "--porcelain=v1", "--branch"])?;
    Ok(parse_status(&out.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn parses_branch_and_entries() {
        let s = parse_status(
            "## main...origin/main [ahead 1, behind 2]\n M src/main.rs\nA  new.rs\nMM both.rs\n?? scratch.txt\nR  old.rs -> renamed.rs\n",
        );
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!(s.ahead, 1);
        assert_eq!(s.behind, 2);
        assert_eq!(s.entries.len(), 5);
        assert_eq!(s.staged_count(), 3);
        assert_eq!(s.unstaged_count(), 2);
        assert_eq!(s.untracked_count(), 1);
        assert_eq!(s.entries[4].orig_path.as_deref(), Some("old.rs"));
        assert_eq!(s.entries[4].path, "renamed.rs");
        assert!(!s.is_clean());
    }

    #[test]
    fn no_commits_yet_branch() {
        let s = parse_status("## No commits yet on main\n?? a.txt\n");
        assert_eq!(s.branch.as_deref(), Some("main"));
    }

    #[test]
    fn clean_repo_summary() {
        let s = parse_status("## main\n");
        assert!(s.is_clean());
        assert_eq!(s.summary(), "git:main clean");
    }

    #[test]
    fn quoted_paths_and_conflicts() {
        let s = parse_status("## dev\nUU conflict.rs\n M \"spaced name.rs\"\n");
        assert_eq!(s.entries[0].label(), "conflict");
        assert_eq!(s.entries[1].path, "spaced name.rs");
    }

    #[test]
    fn git_status_fail_closed_untrusted() {
        let ws = Workspace::new(PathBuf::from("."));
        assert_eq!(git_status(&ws).unwrap_err(), CoreError::WorkspaceUntrusted);
    }
}
