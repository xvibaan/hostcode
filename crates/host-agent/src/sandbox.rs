//! Sandboxed workspace tools for the agent (V12).
//!
//! The agent may only touch files inside one workspace root, and only
//! with the capability the user granted. Fail-closed rules:
//! - no trust -> no tool runs at all;
//! - read, write and run are separate capabilities, each off by default;
//! - paths are resolved inside the root; `..`, absolute paths and
//!   symlink escapes are refused;
//! - secret-looking files (.env, *.key, *.pem, credentials, id_rsa*)
//!   are never read, listed with content, searched or overwritten;
//! - writes are staged first (diff summary shown) and applied only with
//!   write capability plus explicit approval; apply is atomic
//!   (temp file + rename in the same directory);
//! - commands run without a shell, from a small program allowlist,
//!   with a timeout, capped output and a scrubbed environment.

use std::fmt;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const MAX_READ_BYTES: u64 = 256 * 1024;
pub const MAX_LIST_ENTRIES: usize = 500;
pub const MAX_SEARCH_FILES: usize = 2000;
pub const MAX_SEARCH_MATCHES: usize = 200;
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;
pub const MAX_RUN_TIMEOUT: Duration = Duration::from_secs(120);

/// Programs the agent may run inside the sandbox. No shell, ever.
pub const ALLOWED_PROGRAMS: [&str; 6] = ["cargo", "git", "rustc", "ls", "cat", "pwd"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    Untrusted,
    CapabilityDenied(&'static str),
    PathEscapes(String),
    SecretFile(String),
    NotFound(String),
    TooLarge(String),
    ApprovalRequired,
    ProgramNotAllowed(String),
    TimedOut,
    Io(String),
}

impl fmt::Display for SandboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Untrusted => write!(f, "workspace not trusted; tools blocked (fail-closed)"),
            Self::CapabilityDenied(c) => write!(f, "capability not granted: {c}"),
            Self::PathEscapes(p) => write!(f, "path escapes workspace: {p}"),
            Self::SecretFile(p) => write!(f, "secret-looking file refused: {p}"),
            Self::NotFound(p) => write!(f, "not found: {p}"),
            Self::TooLarge(p) => write!(f, "too large: {p}"),
            Self::ApprovalRequired => write!(f, "write staged; explicit approval required"),
            Self::ProgramNotAllowed(p) => write!(f, "program not in allowlist: {p}"),
            Self::TimedOut => write!(f, "command timed out and was killed"),
            Self::Io(e) => write!(f, "io error: {}", crate::redact(e)),
        }
    }
}

impl std::error::Error for SandboxError {}

#[derive(Debug, Clone, Copy, Default)]
pub struct Capabilities {
    pub read: bool,
    pub write: bool,
    pub run: bool,
}

pub struct Sandbox {
    root: PathBuf, // canonical
    trusted: bool,
    caps: Capabilities,
}

fn is_secret_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == ".env"
        || n.starts_with(".env.")
        || n.ends_with(".key")
        || n.ends_with(".pem")
        || n.starts_with("id_rsa")
        || n.starts_with("id_ed25519")
        || n.contains("credential")
        || n.contains("secret")
        || n == ".netrc"
}

impl Sandbox {
    pub fn new(
        root: impl AsRef<Path>,
        trusted: bool,
        caps: Capabilities,
    ) -> Result<Self, SandboxError> {
        let root = root
            .as_ref()
            .canonicalize()
            .map_err(|e| SandboxError::Io(e.to_string()))?;
        Ok(Self {
            root,
            trusted,
            caps,
        })
    }

    fn gate(&self, cap: bool, name: &'static str) -> Result<(), SandboxError> {
        if !self.trusted {
            return Err(SandboxError::Untrusted);
        }
        if !cap {
            return Err(SandboxError::CapabilityDenied(name));
        }
        Ok(())
    }

    pub fn is_trusted(&self) -> bool {
        self.trusted
    }

    /// Resolve a workspace-relative path, refusing escapes and secrets.
    /// For paths that do not exist yet (staged writes) the parent must
    /// exist and resolve inside the root.
    fn resolve(&self, rel: &str) -> Result<PathBuf, SandboxError> {
        let rel_path = Path::new(rel);
        if rel_path.is_absolute()
            || rel_path.components().any(|c| {
                matches!(
                    c,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err(SandboxError::PathEscapes(rel.to_string()));
        }
        if let Some(name) = rel_path.file_name().and_then(|n| n.to_str()) {
            if is_secret_name(name) {
                return Err(SandboxError::SecretFile(rel.to_string()));
            }
        }
        let joined = self.root.join(rel_path);
        // Canonicalize the deepest existing ancestor and check containment;
        // this catches symlink escapes for both existing and new files.
        let mut probe = joined.as_path();
        loop {
            match probe.canonicalize() {
                Ok(canon) => {
                    if !canon.starts_with(&self.root) {
                        return Err(SandboxError::PathEscapes(rel.to_string()));
                    }
                    break;
                }
                Err(_) => {
                    probe = probe
                        .parent()
                        .ok_or_else(|| SandboxError::PathEscapes(rel.to_string()))?;
                }
            }
        }
        Ok(joined)
    }

    pub fn read_file(&self, rel: &str) -> Result<String, SandboxError> {
        self.gate(self.caps.read, "read")?;
        let path = self.resolve(rel)?;
        let meta = std::fs::metadata(&path).map_err(|_| SandboxError::NotFound(rel.to_string()))?;
        if !meta.is_file() {
            return Err(SandboxError::NotFound(rel.to_string()));
        }
        if meta.len() > MAX_READ_BYTES {
            return Err(SandboxError::TooLarge(rel.to_string()));
        }
        let bytes = std::fs::read(&path).map_err(|e| SandboxError::Io(e.to_string()))?;
        Ok(crate::redact(&String::from_utf8_lossy(&bytes)))
    }

    pub fn list_dir(&self, rel: &str) -> Result<Vec<String>, SandboxError> {
        self.gate(self.caps.read, "read")?;
        let path = if rel.is_empty() || rel == "." {
            self.root.clone()
        } else {
            self.resolve(rel)?
        };
        let mut names = Vec::new();
        let entries =
            std::fs::read_dir(&path).map_err(|_| SandboxError::NotFound(rel.to_string()))?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".git" || name == "target" {
                continue;
            }
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            names.push(if is_dir { format!("{name}/") } else { name });
            if names.len() >= MAX_LIST_ENTRIES {
                break;
            }
        }
        names.sort();
        Ok(names)
    }

    /// Literal text search over the workspace, bounded and redacted.
    pub fn search_text(&self, needle: &str) -> Result<Vec<String>, SandboxError> {
        self.gate(self.caps.read, "read")?;
        if needle.is_empty() {
            return Err(SandboxError::Io("empty search".into()));
        }
        let mut matches = Vec::new();
        let mut stack = vec![self.root.clone()];
        let mut files_seen = 0usize;
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if name == ".git" || name == "target" {
                    continue;
                }
                let Ok(ft) = entry.file_type() else { continue };
                if ft.is_dir() {
                    if !ft.is_symlink() {
                        stack.push(path);
                    }
                    continue;
                }
                if !ft.is_file() || is_secret_name(&name) {
                    continue;
                }
                files_seen += 1;
                if files_seen > MAX_SEARCH_FILES || matches.len() >= MAX_SEARCH_MATCHES {
                    return Ok(matches);
                }
                if entry.metadata().map(|m| m.len()).unwrap_or(u64::MAX) > MAX_READ_BYTES {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                // Report paths with forward slashes on every OS so search
                // output (and anything parsing it) is identical on Windows.
                let rel = path
                    .strip_prefix(&self.root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                for (i, line) in text.lines().enumerate() {
                    if line.contains(needle) {
                        matches.push(format!("{rel}:{}: {}", i + 1, crate::redact(line.trim())));
                        if matches.len() >= MAX_SEARCH_MATCHES {
                            return Ok(matches);
                        }
                    }
                }
            }
        }
        matches.sort();
        Ok(matches)
    }

    /// Stage a write: returns a diff summary, changes nothing on disk.
    pub fn propose_write(&self, rel: &str, new_content: &str) -> Result<StagedWrite, SandboxError> {
        self.gate(self.caps.write, "write")?;
        let path = self.resolve(rel)?;
        if new_content.len() as u64 > MAX_READ_BYTES * 4 {
            return Err(SandboxError::TooLarge(rel.to_string()));
        }
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let (added, removed) = line_diff_counts(&old, new_content);
        let creates_file = !path.exists();
        Ok(StagedWrite {
            rel: rel.to_string(),
            path,
            new_content: new_content.to_string(),
            added,
            removed,
            creates_file,
        })
    }

    /// Apply a staged write. Requires write capability AND approval.
    pub fn apply_write(&self, staged: &StagedWrite, approved: bool) -> Result<(), SandboxError> {
        self.gate(self.caps.write, "write")?;
        if !approved {
            return Err(SandboxError::ApprovalRequired);
        }
        // Re-resolve at apply time: the tree may have changed since staging.
        let path = self.resolve(&staged.rel)?;
        if path != staged.path {
            return Err(SandboxError::PathEscapes(staged.rel.clone()));
        }
        let parent = path
            .parent()
            .ok_or_else(|| SandboxError::Io("no parent".into()))?;
        let tmp = parent.join(format!(".hostcode-tmp-{}", std::process::id()));
        std::fs::write(&tmp, &staged.new_content).map_err(|e| SandboxError::Io(e.to_string()))?;
        std::fs::rename(&tmp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            SandboxError::Io(e.to_string())
        })
    }

    /// Run an allowlisted program, no shell, scrubbed env, capped output.
    pub fn run(
        &self,
        program: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<RunOutput, SandboxError> {
        self.gate(self.caps.run, "run")?;
        if !ALLOWED_PROGRAMS.contains(&program) {
            return Err(SandboxError::ProgramNotAllowed(program.to_string()));
        }
        if args.iter().any(|a| a.chars().any(|c| c.is_control())) {
            return Err(SandboxError::Io("control character in argument".into()));
        }
        let timeout = timeout.min(MAX_RUN_TIMEOUT);
        let mut child = Command::new(program)
            .args(args)
            .current_dir(&self.root)
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", std::env::var("HOME").unwrap_or_default())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| SandboxError::Io(e.to_string()))?;
        let deadline = Instant::now() + timeout;
        loop {
            match child
                .try_wait()
                .map_err(|e| SandboxError::Io(e.to_string()))?
            {
                Some(status) => {
                    let mut stdout = String::new();
                    let mut stderr = String::new();
                    if let Some(mut pipe) = child.stdout.take() {
                        let _ = pipe
                            .by_ref()
                            .take(MAX_OUTPUT_BYTES as u64)
                            .read_to_string(&mut stdout);
                    }
                    if let Some(mut pipe) = child.stderr.take() {
                        let _ = pipe
                            .by_ref()
                            .take(MAX_OUTPUT_BYTES as u64)
                            .read_to_string(&mut stderr);
                    }
                    return Ok(RunOutput {
                        exit_code: status.code(),
                        stdout: crate::redact(&stdout),
                        stderr: crate::redact(&stderr),
                    });
                }
                None => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(SandboxError::TimedOut);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct StagedWrite {
    pub rel: String,
    path: PathBuf,
    new_content: String,
    pub added: usize,
    pub removed: usize,
    pub creates_file: bool,
}

impl StagedWrite {
    pub fn summary(&self) -> String {
        format!(
            "{} {} (+{} -{} lines)",
            if self.creates_file { "create" } else { "edit" },
            self.rel,
            self.added,
            self.removed
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Simple multiset line diff counts for the staged-write summary.
fn line_diff_counts(old: &str, new: &str) -> (usize, usize) {
    use std::collections::HashMap;
    let mut counts: HashMap<&str, i64> = HashMap::new();
    for line in old.lines() {
        *counts.entry(line).or_default() += 1;
    }
    for line in new.lines() {
        *counts.entry(line).or_default() -= 1;
    }
    let removed = counts
        .values()
        .filter(|v| **v > 0)
        .map(|v| *v as usize)
        .sum();
    let added = counts
        .values()
        .filter(|v| **v < 0)
        .map(|v| (-*v) as usize)
        .sum();
    (added, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hostcode-sandbox-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("src/main.rs"),
            "fn main() { println!(\"host\"); }\n",
        )
        .unwrap();
        std::fs::write(dir.join(".env"), "KEY=sk-1234567890abcdefghij\n").unwrap();
        dir
    }

    fn all_caps() -> Capabilities {
        Capabilities {
            read: true,
            write: true,
            run: true,
        }
    }

    #[test]
    fn gates_fail_closed() {
        let root = temp_root("gates");
        let untrusted = Sandbox::new(&root, false, all_caps()).unwrap();
        assert_eq!(
            untrusted.read_file("src/main.rs"),
            Err(SandboxError::Untrusted)
        );
        let no_caps = Sandbox::new(&root, true, Capabilities::default()).unwrap();
        assert!(matches!(
            no_caps.read_file("src/main.rs"),
            Err(SandboxError::CapabilityDenied("read"))
        ));
        assert!(matches!(
            no_caps.run("ls", &[], Duration::from_secs(5)),
            Err(SandboxError::CapabilityDenied("run"))
        ));
    }

    #[test]
    fn escapes_and_secrets_refused() {
        let root = temp_root("escape");
        let sb = Sandbox::new(&root, true, all_caps()).unwrap();
        assert!(matches!(
            sb.read_file("../outside.txt"),
            Err(SandboxError::PathEscapes(_))
        ));
        assert!(matches!(
            sb.read_file("/etc/passwd"),
            Err(SandboxError::PathEscapes(_))
        ));
        assert!(matches!(
            sb.read_file(".env"),
            Err(SandboxError::SecretFile(_))
        ));
        // Symlink escape.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc", root.join("link")).unwrap();
            assert!(matches!(
                sb.read_file("link/passwd"),
                Err(SandboxError::PathEscapes(_))
            ));
        }
        assert!(sb.read_file("src/main.rs").unwrap().contains("fn main"));
    }

    #[test]
    fn staged_write_needs_approval_then_applies() {
        let root = temp_root("write");
        let sb = Sandbox::new(&root, true, all_caps()).unwrap();
        let staged = sb
            .propose_write("src/main.rs", "fn main() { println!(\"v12\"); }\n")
            .unwrap();
        assert_eq!((staged.added, staged.removed), (1, 1));
        // Nothing changed before approval.
        assert!(sb.read_file("src/main.rs").unwrap().contains("host"));
        assert_eq!(
            sb.apply_write(&staged, false),
            Err(SandboxError::ApprovalRequired)
        );
        sb.apply_write(&staged, true).unwrap();
        assert!(sb.read_file("src/main.rs").unwrap().contains("v12"));
    }

    #[test]
    fn search_and_list_bounded_and_secret_free() {
        let root = temp_root("search");
        let sb = Sandbox::new(&root, true, all_caps()).unwrap();
        let hits = sb.search_text("println").unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].starts_with("src/main.rs:1:"), "hit: {}", hits[0]);
        assert!(
            !hits[0].contains('\\'),
            "path must use forward slashes: {}",
            hits[0]
        );
        assert!(sb.search_text("sk-1234").unwrap().is_empty()); // .env never searched
        let names = sb.list_dir("").unwrap();
        assert!(names.contains(&"src/".to_string()));
    }

    #[test]
    fn run_allowlist_and_output() {
        let root = temp_root("run");
        let sb = Sandbox::new(&root, true, all_caps()).unwrap();
        assert!(matches!(
            sb.run("rm", &["-rf", "."], Duration::from_secs(5)),
            Err(SandboxError::ProgramNotAllowed(_))
        ));
        assert!(matches!(
            sb.run("sh", &["-c", "ls"], Duration::from_secs(5)),
            Err(SandboxError::ProgramNotAllowed(_))
        ));
        let out = sb.run("ls", &["src"], Duration::from_secs(10)).unwrap();
        assert_eq!(out.exit_code, Some(0));
        assert!(out.stdout.contains("main.rs"));
    }
}
