//! Integrated terminal (V3), fail-closed.
//!
//! Running a command inside a workspace is an execution-style action: it is
//! blocked until the workspace is explicitly trusted (V1 trust gate).
//! Commands run directly (no shell string interpolation), output is capped,
//! and captured output passes through secret redaction.

use crate::{redact_secrets, CoreError, Workspace};
use std::path::Path;
use std::process::{Command, Stdio};

/// Captured output cap per stream, in bytes.
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalOutput {
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

/// Run `program args...` in the workspace root.
///
/// Refuses with `WorkspaceUntrusted` unless trust was granted. There is no
/// shell: arguments are passed as-is, so `; rm -rf` in an argument is data,
/// not a second command.
pub fn run_in_workspace(
    ws: &Workspace,
    program: &str,
    args: &[&str],
) -> Result<TerminalOutput, CoreError> {
    ws.require_trusted()?;
    Ok(run_captured(ws.root(), program, args))
}

fn cap(bytes: &[u8]) -> (String, bool) {
    let truncated = bytes.len() > MAX_OUTPUT_BYTES;
    let slice = &bytes[..bytes.len().min(MAX_OUTPUT_BYTES)];
    (redact_secrets(&String::from_utf8_lossy(slice)), truncated)
}

fn run_captured(cwd: &Path, program: &str, args: &[&str]) -> TerminalOutput {
    match Command::new(program)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
    {
        Ok(out) => {
            let (stdout, t1) = cap(&out.stdout);
            let (stderr, t2) = cap(&out.stderr);
            TerminalOutput {
                status: out.status.code(),
                stdout,
                stderr,
                truncated: t1 || t2,
            }
        }
        Err(e) => TerminalOutput {
            status: None,
            stdout: String::new(),
            stderr: redact_secrets(&format!("cannot run {program}: {e}")),
            truncated: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn untrusted_workspace_blocks_execution() {
        let ws = Workspace::new(PathBuf::from("."));
        assert_eq!(
            run_in_workspace(&ws, "echo", &["hi"]).unwrap_err(),
            CoreError::WorkspaceUntrusted
        );
    }

    #[test]
    fn trusted_workspace_runs_and_captures() {
        let mut ws = Workspace::new(PathBuf::from("."));
        ws.grant_trust();
        let out = run_in_workspace(&ws, "echo", &["hostcode-terminal-ok"]).unwrap();
        assert_eq!(out.status, Some(0));
        assert!(out.stdout.contains("hostcode-terminal-ok"));
    }

    #[test]
    fn output_is_secret_redacted() {
        let mut ws = Workspace::new(PathBuf::from("."));
        ws.grant_trust();
        let out = run_in_workspace(&ws, "echo", &["password=hunter2"]).unwrap();
        assert!(!out.stdout.contains("hunter2"), "{}", out.stdout);
    }

    #[test]
    fn missing_program_is_reported_not_panicked() {
        let mut ws = Workspace::new(PathBuf::from("."));
        ws.grant_trust();
        let out = run_in_workspace(&ws, "hostcode-no-such-program-xyz", &[]).unwrap();
        assert_eq!(out.status, None);
        assert!(out.stderr.contains("cannot run"));
    }
}
