//! HostCode V1 — command-line editor by ViBAAN (HOST AI code editor).
//!
//! Usage:
//!   hostcode <file>          view a file with line numbers
//!   hostcode edit <file>     interactive line editor (REPL commands)
//!   hostcode check <file>    print stats; exit non-zero if unreadable
//!   hostcode --version

use host_core::{redact_secrets, Buffer};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

const VERSION: &str = "hostcode 0.1.0 (V1)";

fn print_buffer(buf: &Buffer) {
    let width = buf.line_count().to_string().len();
    for (i, line) in buf.lines().iter().enumerate() {
        println!("{:>width$} | {}", i + 1, line, width = width);
    }
    let c = buf.cursor();
    let (lines, words, chars) = buf.stats();
    println!(
        "-- cursor {}:{} | {lines} lines, {words} words, {chars} chars{}",
        c.line + 1,
        c.col + 1,
        if buf.is_dirty() { " | unsaved" } else { "" }
    );
}

fn load(path: &PathBuf) -> io::Result<Buffer> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Buffer::from_text(&text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Buffer::new()),
        Err(e) => Err(e),
    }
}

fn edit(path: PathBuf) -> io::Result<()> {
    let mut buf = load(&path)?;
    println!("{VERSION} — editing {}", path.display());
    println!("commands: show | insert <text> | newline | backspace | goto <line> <col>");
    println!("          find <text> | replace <old> <new> | undo | redo | save | quit");
    print_buffer(&buf);
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    loop {
        print!("hostcode> ");
        stdout.flush()?;
        let mut raw = String::new();
        if stdin.lock().read_line(&mut raw)? == 0 {
            break; // EOF
        }
        let raw = raw.trim_end_matches(['\n', '\r']);
        let (cmd, rest) = match raw.split_once(' ') {
            Some((c, r)) => (c, r),
            None => (raw, ""),
        };
        match cmd {
            "quit" | "q" | "exit" => break,
            "show" => print_buffer(&buf),
            "insert" => {
                buf.insert_text(rest);
                print_buffer(&buf);
            }
            "newline" => {
                buf.insert_char('\n');
                print_buffer(&buf);
            }
            "backspace" => {
                buf.backspace();
                print_buffer(&buf);
            }
            "goto" => {
                let mut it = rest.split_whitespace();
                let line: usize = it.next().and_then(|s| s.parse().ok()).unwrap_or(1);
                let col: usize = it.next().and_then(|s| s.parse().ok()).unwrap_or(1);
                buf.goto(line.saturating_sub(1), col.saturating_sub(1));
                print_buffer(&buf);
            }
            "find" => match buf.find_all(rest) {
                Ok(hits) => {
                    for (l, c) in &hits {
                        println!("  {}:{}", l + 1, c + 1);
                    }
                    println!("{} match(es)", hits.len());
                }
                Err(e) => println!("error: {e}"),
            },
            "replace" => match rest.split_once(' ') {
                Some((old, new)) => match buf.replace_all(old, new) {
                    Ok(n) => println!("replaced {n} occurrence(s)"),
                    Err(e) => println!("error: {e}"),
                },
                None => println!("usage: replace <old> <new>"),
            },
            "undo" => println!("{}", if buf.undo() { "undone" } else { "nothing to undo" }),
            "redo" => println!("{}", if buf.redo() { "redone" } else { "nothing to redo" }),
            "save" => {
                std::fs::write(&path, buf.text())?;
                buf.mark_saved();
                println!("saved {}", path.display());
            }
            "" => {}
            other => println!("unknown command: {}", redact_secrets(other)),
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") | Some("-V") => {
            println!("{VERSION}");
            ExitCode::SUCCESS
        }
        Some("--help") | Some("-h") | None => {
            println!("{VERSION} — HOST AI code editor by ViBAAN");
            println!("usage: hostcode <file> | hostcode edit <file> | hostcode check <file>");
            ExitCode::SUCCESS
        }
        Some("edit") => match args.get(1) {
            Some(file) => match edit(PathBuf::from(file)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            },
            None => {
                eprintln!("usage: hostcode edit <file>");
                ExitCode::FAILURE
            }
        },
        Some("check") => match args.get(1) {
            Some(file) => match std::fs::read_to_string(file) {
                Ok(text) => {
                    let buf = Buffer::from_text(&text);
                    let (lines, words, chars) = buf.stats();
                    println!("{file}: {lines} lines, {words} words, {chars} chars");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: cannot read {file}: {e}");
                    ExitCode::FAILURE
                }
            },
            None => {
                eprintln!("usage: hostcode check <file>");
                ExitCode::FAILURE
            }
        },
        Some(file) => match load(&PathBuf::from(file)) {
            Ok(buf) => {
                print_buffer(&buf);
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: cannot read {file}: {e}");
                ExitCode::FAILURE
            }
        },
    }
}
