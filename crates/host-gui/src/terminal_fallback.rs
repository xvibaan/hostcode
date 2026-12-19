//! Last-resort software-only fallback: when neither wgpu nor glow/OpenGL
//! can start (Windows Server RDP with no GPU adapter and OpenGL < 2.0),
//! run the zero-dependency terminal workbench from host-core in-process.
//! No extra binary, no GPU, no bundled Mesa DLLs — the app always opens.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use host_core::workbench::Workbench;

pub fn run(files: &[PathBuf], reason: &str) -> io::Result<()> {
    let mut wb = Workbench::new(PathBuf::from("."));
    for f in files {
        match std::fs::read_to_string(f) {
            Ok(text) => {
                wb.session.open(f.clone(), &text);
            }
            Err(e) => wb.push_terminal(&format!("open {} failed: {e}", f.display())),
        }
    }
    if wb.session.tab_count() == 0 {
        wb.session.open_untitled();
    }
    wb.push_terminal("terminal fallback (no GPU needed)");
    println!("HostCode — terminal mode");
    println!("GUI could not start on this machine: {reason}");
    println!("commands: open <file> | tab <n> | insert <text> | save | show | quit");
    println!("{}", wb.render_frame(100, 28));
    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    loop {
        print!("hostcode> ");
        io::stdout().flush()?;
        let Some(line) = lines.next() else { break };
        if !handle(&mut wb, &line?) {
            break;
        }
    }
    Ok(())
}

/// Returns false when the user asked to quit. Split out for tests.
fn handle(wb: &mut Workbench, line: &str) -> bool {
    let (cmd, rest) = match line.trim().split_once(char::is_whitespace) {
        Some((c, r)) => (c, r.trim()),
        None => (line.trim(), ""),
    };
    match cmd {
        "quit" | "q" | "exit" => return false,
        "show" | "" => {}
        "open" if !rest.is_empty() => match std::fs::read_to_string(rest) {
            Ok(text) => {
                wb.session.open(PathBuf::from(rest), &text);
            }
            Err(e) => wb.push_terminal(&format!("open {rest} failed: {e}")),
        },
        "tab" => {
            if let Ok(n) = rest.parse::<usize>() {
                if n >= 1 {
                    wb.session.switch(n - 1);
                }
            }
        }
        "insert" => {
            if let Some(t) = wb.session.active_tab_mut() {
                t.buffer.insert_text(rest);
            }
        }
        "save" => {
            let saved = match wb.session.active_tab_mut() {
                Some(t) => match t.path.clone() {
                    Some(path) => match std::fs::write(&path, t.buffer.text()) {
                        Ok(()) => {
                            t.buffer.mark_saved();
                            Some(format!("saved {}", path.display()))
                        }
                        Err(e) => Some(format!("save failed: {e}")),
                    },
                    None => Some("untitled tab: nothing to save".to_string()),
                },
                None => None,
            };
            if let Some(msg) = saved {
                wb.push_terminal(&msg);
            }
        }
        other => wb.push_terminal(&format!("unknown command: {other}")),
    }
    println!("{}", wb.render_frame(100, 28));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_opens_edits_and_quits_without_gpu() {
        let mut wb = Workbench::new(PathBuf::from("."));
        wb.session.open_untitled();
        assert!(handle(&mut wb, "insert hello"));
        assert!(wb.session.active_tab().unwrap().buffer.text().contains("hello"));
        assert!(handle(&mut wb, "show"));
        assert!(!handle(&mut wb, "quit"));
    }
}
