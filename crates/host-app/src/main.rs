//! HostCode — command-line editor by ViBAAN (HOST AI code editor).
//!
//! V1: view / edit / check a single file.
//! V2: file explorer, multi-buffer tab sessions, config and themes.
//!
//! Usage:
//!   hostcode <file>            view a file with line numbers
//!   hostcode edit <file>       interactive line editor (REPL commands)
//!   hostcode session <file...> multi-buffer session with tabs
//!   hostcode explore [dir]     print the workspace file tree
//!   hostcode config            show the effective config
//!   hostcode check <file>      print stats; exit non-zero if unreadable
//!   hostcode --version

use host_core::config::Config;
use host_core::explorer::{explore, render_tree, ExplorerOptions};
use host_core::session::Session;
use host_core::{redact_secrets, Buffer};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const VERSION: &str = "hostcode 0.2.0 (V2)";

/// Effective config: `./.hostcode` in the current directory if present,
/// otherwise defaults. Warnings go to stderr, never silently dropped.
fn load_config() -> Config {
    match std::fs::read_to_string(".hostcode") {
        Ok(text) => {
            let (cfg, warnings) = Config::parse(&text);
            for w in warnings {
                eprintln!("config warning: {}", redact_secrets(&w));
            }
            cfg
        }
        Err(_) => Config::default(),
    }
}

fn print_buffer(buf: &Buffer, cfg: &Config) {
    let width = buf.line_count().to_string().len();
    for (i, line) in buf.lines().iter().enumerate() {
        if cfg.line_numbers {
            println!("{:>width$} | {}", i + 1, line, width = width);
        } else {
            println!("{line}");
        }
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

fn load(path: &Path) -> io::Result<Buffer> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Buffer::from_text(&text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Buffer::new()),
        Err(e) => Err(e),
    }
}

/// Shared REPL edit commands against one buffer. Returns false on quit.
fn edit_command(buf: &mut Buffer, path: Option<&Path>, cmd: &str, rest: &str, cfg: &Config) -> io::Result<bool> {
    match cmd {
        "quit" | "q" | "exit" => return Ok(false),
        "show" => print_buffer(buf, cfg),
        "insert" => {
            buf.insert_text(rest);
            print_buffer(buf, cfg);
        }
        "newline" => {
            buf.insert_char('\n');
            print_buffer(buf, cfg);
        }
        "backspace" => {
            buf.backspace();
            print_buffer(buf, cfg);
        }
        "goto" => {
            let mut it = rest.split_whitespace();
            let line: usize = it.next().and_then(|s| s.parse().ok()).unwrap_or(1);
            let col: usize = it.next().and_then(|s| s.parse().ok()).unwrap_or(1);
            buf.goto(line.saturating_sub(1), col.saturating_sub(1));
            print_buffer(buf, cfg);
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
        "save" => match path {
            Some(p) => {
                std::fs::write(p, buf.text())?;
                buf.mark_saved();
                println!("saved {}", p.display());
            }
            None => println!("untitled tab: use `saveas <path>`"),
        },
        "" => {}
        other => println!("unknown command: {}", redact_secrets(other)),
    }
    Ok(true)
}

fn read_command(stdin: &io::Stdin) -> io::Result<Option<(String, String)>> {
    let mut raw = String::new();
    if stdin.lock().read_line(&mut raw)? == 0 {
        return Ok(None); // EOF
    }
    let raw = raw.trim_end_matches(['\n', '\r']);
    let (cmd, rest) = match raw.split_once(' ') {
        Some((c, r)) => (c.to_string(), r.to_string()),
        None => (raw.to_string(), String::new()),
    };
    Ok(Some((cmd, rest)))
}

fn edit(path: PathBuf, cfg: &Config) -> io::Result<()> {
    let mut buf = load(&path)?;
    println!("{VERSION} — editing {}", path.display());
    println!("commands: show | insert <text> | newline | backspace | goto <line> <col>");
    println!("          find <text> | replace <old> <new> | undo | redo | save | quit");
    print_buffer(&buf, cfg);
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    loop {
        print!("hostcode> ");
        stdout.flush()?;
        let Some((cmd, rest)) = read_command(&stdin)? else { break };
        if !edit_command(&mut buf, Some(&path), &cmd, &rest, cfg)? {
            break;
        }
    }
    Ok(())
}

/// V2 multi-buffer session: several files open as tabs in one REPL.
/// Tab commands: tabs | open <file> | tab <n> | next | prev | close [force]
/// plus every single-file edit command, applied to the active tab.
fn session(files: &[String], cfg: &Config) -> io::Result<()> {
    let mut sess = Session::new();
    for f in files {
        let buf = load(Path::new(f))?;
        sess.open(PathBuf::from(f), &buf.text());
    }
    if sess.tab_count() == 0 {
        sess.open_untitled();
    }
    println!("{VERSION} — session, {} tab(s)", sess.tab_count());
    println!("tab commands: tabs | open <file> | tab <n> | next | prev | close [force] | saveas <path>");
    println!("edit commands work on the active tab (show/insert/find/replace/undo/redo/save/quit)");
    println!("{}", sess.tab_bar());
    if let Some(t) = sess.active_tab() {
        print_buffer(&t.buffer, cfg);
    }
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    loop {
        print!("hostcode> ");
        stdout.flush()?;
        let Some((cmd, rest)) = read_command(&stdin)? else { break };
        match cmd.as_str() {
            "tabs" => println!("{}", sess.tab_bar()),
            "open" if !rest.is_empty() => {
                let buf = load(Path::new(&rest))?;
                sess.open(PathBuf::from(&rest), &buf.text());
                println!("{}", sess.tab_bar());
            }
            "tab" => {
                let n: usize = rest.trim().parse().unwrap_or(0);
                if n >= 1 && sess.switch(n - 1) {
                    println!("{}", sess.tab_bar());
                } else {
                    println!("no tab {n}");
                }
            }
            "next" => {
                sess.next_tab();
                println!("{}", sess.tab_bar());
            }
            "prev" => {
                sess.prev_tab();
                println!("{}", sess.tab_bar());
            }
            "close" => {
                let force = rest.trim() == "force";
                let idx = sess.active_index();
                if sess.close(idx, force) {
                    println!("closed. {}", sess.tab_bar());
                    if sess.tab_count() == 0 {
                        break;
                    }
                } else {
                    println!("tab has unsaved edits; `close force` to drop them");
                }
            }
            "saveas" if !rest.is_empty() => {
                if let Some(t) = sess.active_tab_mut() {
                    std::fs::write(&rest, t.buffer.text())?;
                    t.path = Some(PathBuf::from(&rest));
                    t.buffer.mark_saved();
                    println!("saved {rest}");
                }
            }
            _ => {
                let Some(t) = sess.active_tab_mut() else { break };
                let path = t.path.clone();
                if !edit_command(&mut t.buffer, path.as_deref(), &cmd, &rest, cfg)? {
                    if sess.dirty_count() > 0 {
                        println!("warning: {} tab(s) still unsaved", sess.dirty_count());
                    }
                    break;
                }
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cfg = load_config();
    let run = |r: io::Result<()>| match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    };
    match args.first().map(String::as_str) {
        Some("--version") | Some("-V") => {
            println!("{VERSION}");
            ExitCode::SUCCESS
        }
        Some("--help") | Some("-h") | None => {
            println!("{VERSION} — HOST AI code editor by ViBAAN");
            println!("usage: hostcode <file> | hostcode edit <file> | hostcode session <file...>");
            println!("       hostcode explore [dir] | hostcode config | hostcode check <file>");
            ExitCode::SUCCESS
        }
        Some("explore") => {
            let dir = args.get(1).map(String::as_str).unwrap_or(".");
            let opts = ExplorerOptions { show_hidden: cfg.show_hidden, ..Default::default() };
            let entries = explore(Path::new(dir), opts);
            print!("{}", render_tree(&entries));
            println!("-- {} entries in {dir}", entries.len());
            ExitCode::SUCCESS
        }
        Some("config") => {
            print!("{}", cfg.to_text());
            ExitCode::SUCCESS
        }
        Some("edit") => match args.get(1) {
            Some(file) => run(edit(PathBuf::from(file), &cfg)),
            None => {
                eprintln!("usage: hostcode edit <file>");
                ExitCode::FAILURE
            }
        },
        Some("session") => run(session(&args[1..], &cfg)),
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
        Some(file) => match load(Path::new(file)) {
            Ok(buf) => {
                print_buffer(&buf, &cfg);
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: cannot read {file}: {e}");
                ExitCode::FAILURE
            }
        },
    }
}
