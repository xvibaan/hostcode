//! HostCode — command-line editor by ViBAAN (HOST AI code editor).
//!
//! V1: view / edit / check a single file.
//! V2: file explorer, multi-buffer tab sessions, config and themes.
//! V3: syntax highlighting, trust-gated terminal, project-wide search.
//! V4: LSP client — diagnostics, hover, go-to-definition, completion.
//! V5: workbench shell (split views) + extension API with trust gates.
//! V6: native graphical window (X11, zero dependencies).
//! V7: command palette + git status.
//! V8: API-first agent foundation (host-ai-api).
//! V9: provider catalog/router, mission loop, ai CLI.
//! V10: agent pane in workbench + NDJSON agent API.
//!
//! Usage:
//!   hostcode <file>            view a file with line numbers
//!   hostcode edit <file>       interactive line editor (REPL commands)
//!   hostcode session <file...> multi-buffer session with tabs
//!   hostcode explore [dir]     print the workspace file tree
//!   hostcode config            show the effective config
//!   hostcode highlight <file>  view with syntax highlighting (theme colours)
//!   hostcode search <q> [dir]  project-wide literal search
//!   hostcode run --trust -- <cmd...>  run a command (trusted workspace only)
//!   hostcode lsp <file> [line col] --trust -- <server...>  LSP session
//!   hostcode workbench [file...]  split-view shell (explorer/editor/terminal)
//!   hostcode ext check <manifest> [--trust]  validate + gate an extension
//!   hostcode gui [file...]     graphical window (X11; --self-test proves it)
//!   hostcode palette [query]   fuzzy command palette
//!   hostcode git status --trust  git status (trusted workspace only)
//!   hostcode ai providers|models|plan <goal>  API-first agent (env keys only)
//!   hostcode check <file>      print stats; exit non-zero if unreadable
//!   hostcode --version

use host_core::config::Config;
use host_core::explorer::{explore, render_tree, ExplorerOptions};
use host_core::highlight::{highlight_line, Language};
use host_core::extension::{self, Manifest, Permission};
use host_core::git;
use host_core::gui;
use host_core::palette;
use host_core::lsp::{self, LspServer};
use host_core::workbench::Workbench;
use host_core::search::search_project;
use host_core::session::Session;
use host_core::terminal::run_in_workspace;
use host_core::theme;
use host_core::{redact_secrets, Buffer, Workspace};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const VERSION: &str = concat!("hostcode ", env!("CARGO_PKG_VERSION"));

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

/// V3: print a buffer with syntax highlighting in the configured theme.
fn print_highlighted(buf: &Buffer, path: &Path, cfg: &Config) {
    let lang = Language::from_path(&path.to_string_lossy());
    let theme = theme::by_name(&cfg.theme).unwrap_or(theme::HOST_DARK);
    let width = buf.line_count().to_string().len();
    for (i, line) in buf.lines().iter().enumerate() {
        println!("{:>width$} | {}", i + 1, highlight_line(line, lang, theme), width = width);
    }
    println!("-- {} lines, theme {}", buf.line_count(), theme.name);
}


/// V4: one LSP session against a user-chosen language server.
/// Fail-closed: without --trust the server never starts.
fn lsp_session(args: &[String]) -> ExitCode {
    let Some(file) = args.first() else {
        eprintln!("usage: hostcode lsp <file> [line col] --trust -- <server...>");
        return ExitCode::FAILURE;
    };
    let rest = &args[1..];
    let mut line: i64 = 0;
    let mut col: i64 = 0;
    let mut idx = 0;
    if rest.len() >= 2 {
        if let (Ok(l), Ok(c)) = (rest[0].parse::<i64>(), rest[1].parse::<i64>()) {
            line = (l - 1).max(0);
            col = (c - 1).max(0);
            idx = 2;
        }
    }
    let tail = &rest[idx..];
    let trusted = tail.first().map(String::as_str) == Some("--trust");
    let server: Vec<&str> = tail
        .iter()
        .skip(if trusted { 1 } else { 0 })
        .skip_while(|a| a.as_str() == "--")
        .map(String::as_str)
        .collect();
    if server.is_empty() {
        eprintln!("usage: hostcode lsp <file> [line col] --trust -- <server...>");
        return ExitCode::FAILURE;
    }
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read {file}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut ws = Workspace::new(PathBuf::from("."));
    if trusted {
        ws.grant_trust();
    }
    let mut srv = match LspServer::launch(&ws, server[0], &server[1..]) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e} (grant trust with: hostcode lsp <file> --trust -- <server...>)");
            return ExitCode::FAILURE;
        }
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let root_uri = format!("file://{}", cwd.display());
    let abs = cwd.join(file);
    let uri = format!("file://{}", abs.display());
    let lang = match Path::new(file).extension().and_then(|e| e.to_str()) {
        Some("rs") => "rust",
        Some("py") => "python",
        Some("js") | Some("mjs") => "javascript",
        Some("ts") => "typescript",
        Some("md") => "markdown",
        _ => "plaintext",
    };
    let run = (|| -> Result<(), Box<dyn std::error::Error>> {
        let (init, _) = srv.call(|id| lsp::initialize_request(id, &root_uri))?;
        let server_name = init
            .get("serverInfo")
            .and_then(|s| s.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or("language server");
        println!("connected: {}", redact_secrets(server_name));
        srv.notify(&lsp::initialized_notification())?;
        srv.notify(&lsp::did_open_notification(&uri, lang, 1, &text))?;
        let (hover, diags) = srv.call(|id| lsp::hover_request(id, &uri, line, col))?;
        for (duri, ds) in &diags {
            for d in ds {
                println!(
                    "diagnostic {} {}:{}:{} {}",
                    d.severity_name(),
                    duri,
                    d.line + 1,
                    d.character + 1,
                    d.message
                );
            }
        }
        match lsp::hover_text(&hover) {
            Some(t) => println!("hover: {t}"),
            None => println!("hover: (none)"),
        }
        let (def, _) = srv.call(|id| lsp::definition_request(id, &uri, line, col))?;
        let targets = lsp::definition_targets(&def);
        if targets.is_empty() {
            println!("definition: (none)");
        }
        for (turi, tl, tc) in targets {
            println!("definition: {turi}:{}:{}", tl + 1, tc + 1);
        }
        let (comp, _) = srv.call(|id| lsp::completion_request(id, &uri, line, col))?;
        let labels = lsp::completion_labels(&comp, 20);
        println!("completion: {}", labels.join(", "));
        Ok(())
    })();
    srv.shutdown();
    match run {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {}", redact_secrets(&e.to_string()));
            ExitCode::FAILURE
        }
    }
}


/// V5: split-view workbench shell. Commands: open <file> | tab <n> |
/// focus | explorer | terminal | insert <text> | save | show | quit
fn workbench(files: &[String], cfg: &Config) -> io::Result<()> {
    let mut wb = Workbench::new(PathBuf::from("."));
    for f in files {
        let buf = load(Path::new(f))?;
        wb.session.open(PathBuf::from(f), &buf.text());
    }
    if wb.session.tab_count() == 0 {
        wb.session.open_untitled();
    }
    wb.push_terminal("HostCode workbench ready (zero telemetry)");
    println!("{VERSION} — workbench");
    println!("commands: open <file> | tab <n> | focus | explorer | terminal | insert <text> | save | show | quit");
    println!("{}", wb.render_frame(100, 28));
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    loop {
        print!("workbench> ");
        stdout.flush()?;
        let Some((cmd, rest)) = read_command(&stdin)? else { break };
        match cmd.as_str() {
            "quit" | "q" | "exit" => break,
            "show" => println!("{}", wb.render_frame(100, 28)),
            "focus" => {
                wb.focus_next();
                println!("{}", wb.render_frame(100, 28));
            }
            "explorer" => {
                wb.toggle_explorer();
                println!("{}", wb.render_frame(100, 28));
            }
            "terminal" => {
                wb.toggle_terminal();
                println!("{}", wb.render_frame(100, 28));
            }
            "open" if !rest.is_empty() => {
                let buf = load(Path::new(&rest))?;
                wb.session.open(PathBuf::from(&rest), &buf.text());
                println!("{}", wb.render_frame(100, 28));
            }
            "tab" => {
                let n: usize = rest.trim().parse().unwrap_or(0);
                if n >= 1 {
                    wb.session.switch(n - 1);
                }
                println!("{}", wb.render_frame(100, 28));
            }
            "insert" => {
                if let Some(t) = wb.session.active_tab_mut() {
                    t.buffer.insert_text(&rest);
                }
                println!("{}", wb.render_frame(100, 28));
            }
            "save" => {
                let saved = match wb.session.active_tab_mut() {
                    Some(t) => match t.path.clone() {
                        Some(path) => {
                            std::fs::write(&path, t.buffer.text())?;
                            t.buffer.mark_saved();
                            Some(path)
                        }
                        None => None,
                    },
                    None => None,
                };
                match saved {
                    Some(path) => wb.push_terminal(&format!("saved {}", path.display())),
                    None => wb.push_terminal("untitled tab: nothing to save"),
                }
                println!("{}", wb.render_frame(100, 28));
            }
            "" => {}
            other => println!("unknown command: {}", redact_secrets(other)),
        }
        let _ = cfg;
    }
    Ok(())
}

/// V5: validate an extension manifest and show the trust-gate verdict.
fn ext_check(args: &[String]) -> ExitCode {
    let (Some(cmd), Some(path)) = (args.first(), args.get(1)) else {
        eprintln!("usage: hostcode ext check <manifest> [--trust]");
        return ExitCode::FAILURE;
    };
    if cmd != "check" {
        eprintln!("usage: hostcode ext check <manifest> [--trust]");
        return ExitCode::FAILURE;
    }
    let trusted = args.iter().any(|a| a == "--trust");
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read {path}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let manifest = match Manifest::parse(&text) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("invalid manifest: {}", redact_secrets(&e));
            return ExitCode::FAILURE;
        }
    };
    println!(
        "extension {} {} by {}",
        manifest.name, manifest.version, manifest.publisher
    );
    let mut ws = Workspace::new(PathBuf::from("."));
    if trusted {
        ws.grant_trust();
    }
    match extension::activate(&ws, &manifest) {
        Ok(()) => println!("activate: allowed (trusted workspace)"),
        Err(e) => println!("activate: blocked — {e}"),
    }
    for p in [
        Permission::FsRead,
        Permission::FsWrite,
        Permission::Terminal,
        Permission::Network,
    ] {
        match extension::check(&ws, &manifest, p) {
            Ok(()) => println!("{}: allowed", p.name()),
            Err(e) => println!("{}: denied — {e}", p.name()),
        }
    }
    ExitCode::SUCCESS
}

/// V6: native graphical window over the workbench shell.
fn gui_window(args: &[String]) -> ExitCode {
    let self_test = args.iter().any(|a| a == "--self-test");
    let mut wb = Workbench::new(PathBuf::from("."));
    for f in args.iter().filter(|a| !a.starts_with("--")) {
        match load(Path::new(f)) {
            Ok(buf) => { wb.session.open(PathBuf::from(f), &buf.text()); }
            Err(e) => {
                eprintln!("error: cannot read {f}: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    if wb.session.tab_count() == 0 {
        wb.session.open_untitled();
    }
    wb.push_terminal("HostCode GUI ready (Ctrl+S save, Ctrl+Q quit)");
    match gui::run_gui(&mut wb, self_test) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// V7: fuzzy command palette.
fn palette_cmd(args: &[String]) -> ExitCode {
    let query = args.join(" ");
    let hits = palette::search(&query);
    if hits.is_empty() {
        println!("no command matches: {}", redact_secrets(&query));
        return ExitCode::FAILURE;
    }
    for (cmd, score) in hits.iter().take(12) {
        println!("{score:>4}  {:<28} {:<22} {}", cmd.title, cmd.id, cmd.hint);
    }
    ExitCode::SUCCESS
}

/// V7: git status, fail-closed without --trust.
fn git_cmd(args: &[String]) -> ExitCode {
    if args.first().map(String::as_str) != Some("status") {
        eprintln!("usage: hostcode git status --trust");
        return ExitCode::FAILURE;
    }
    let trusted = args.iter().any(|a| a == "--trust");
    let mut ws = Workspace::new(PathBuf::from("."));
    if trusted {
        ws.grant_trust();
    }
    match git::git_status(&ws) {
        Ok(status) => {
            println!("{}", status.summary());
            if status.ahead > 0 || status.behind > 0 {
                println!("ahead {} behind {}", status.ahead, status.behind);
            }
            for e in &status.entries {
                println!("{}{} {:<16} {}", e.index, e.worktree, e.label(), e.path);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e} (grant trust with: hostcode git status --trust)");
            ExitCode::FAILURE
        }
    }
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
            println!("       hostcode highlight <file> | hostcode search <query> [dir]");
            println!("       hostcode run --trust -- <cmd...>  (fail-closed without --trust)");
            println!("       hostcode lsp <file> [line col] --trust -- <server...>");
            println!("       hostcode workbench [file...] | hostcode ext check <manifest> [--trust]");
            println!("       hostcode gui [file...]  (graphical window, X11)");
            println!("       hostcode palette [query] | hostcode git status --trust");
            println!("       hostcode ai providers | hostcode ai models | hostcode ai plan <goal>");
            println!("       hostcode ai picker | hostcode ai manager | hostcode ai render | hostcode ai doctor");
            println!("       hostcode ai toolloop <goal> --trust [--approve]  (live model tools, key from env)");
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
        Some("highlight") => match args.get(1) {
            Some(file) => match load(Path::new(file)) {
                Ok(buf) => {
                    print_highlighted(&buf, Path::new(file), &cfg);
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: cannot read {file}: {e}");
                    ExitCode::FAILURE
                }
            },
            None => {
                eprintln!("usage: hostcode highlight <file>");
                ExitCode::FAILURE
            }
        },
        Some("search") => match args.get(1) {
            Some(query) => {
                let dir = args.get(2).map(String::as_str).unwrap_or(".");
                match search_project(Path::new(dir), query) {
                    Ok(report) => {
                        for h in &report.hits {
                            println!("{}:{}:{}: {}", h.rel_path, h.line, h.col, h.snippet);
                        }
                        println!(
                            "-- {} hit(s), {} file(s) searched, {} skipped",
                            report.hits.len(),
                            report.files_searched,
                            report.skipped
                        );
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("error: {e}");
                        ExitCode::FAILURE
                    }
                }
            }
            None => {
                eprintln!("usage: hostcode search <query> [dir]");
                ExitCode::FAILURE
            }
        },
        Some("run") => {
            // Fail-closed: execution needs an explicit --trust grant for
            // this invocation; there is no shell, args pass through as-is.
            let rest = &args[1..];
            let trusted = rest.first().map(String::as_str) == Some("--trust");
            let cmd: Vec<&str> = rest
                .iter()
                .skip(if trusted { 1 } else { 0 })
                .skip_while(|a| a.as_str() == "--")
                .map(String::as_str)
                .collect();
            if cmd.is_empty() {
                eprintln!("usage: hostcode run --trust -- <cmd...>");
                return ExitCode::FAILURE;
            }
            let mut ws = Workspace::new(PathBuf::from("."));
            if trusted {
                ws.grant_trust();
            }
            match run_in_workspace(&ws, cmd[0], &cmd[1..]) {
                Ok(out) => {
                    print!("{}", out.stdout);
                    eprint!("{}", out.stderr);
                    if out.truncated {
                        eprintln!("-- output truncated");
                    }
                    match out.status {
                        Some(0) => ExitCode::SUCCESS,
                        Some(code) => ExitCode::from(code.clamp(1, 255) as u8),
                        None => ExitCode::FAILURE,
                    }
                }
                Err(e) => {
                    eprintln!("error: {e} (grant trust with: hostcode run --trust -- <cmd...>)");
                    ExitCode::FAILURE
                }
            }
        }
        Some("lsp") => lsp_session(&args[1..]),
        Some("workbench") => run(workbench(&args[1..], &cfg)),
        Some("ext") => ext_check(&args[1..]),
        Some("gui") => gui_window(&args[1..]),
        Some("palette") => palette_cmd(&args[1..]),
        Some("git") => git_cmd(&args[1..]),
        Some("ai") => ai_cmd(&args[1..]),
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

/// V9: API-first agent CLI. Keys from environment only, never printed.
fn ai_cmd(args: &[String]) -> ExitCode {
    use host_ai_api::{agent, local_tier, ndjson, provider, runtime, slot, tier_spec, thread_cap,
        CancelToken, TrustGate};
    match args.first().map(String::as_str) {
        Some("providers") => {
            for p in provider::CATALOG {
                println!("{} {} model={} key={} configured={}",
                    p.id, if p.local { "local" } else { "api" }, p.default_model,
                    if p.local { "-" } else { p.env_key }, provider::is_configured(p));
            }
            println!("route: {}", provider::route().iter().map(|p| p.id).collect::<Vec<_>>().join(" -> "));
            ExitCode::SUCCESS
        }
        Some("models") => {
            let ram = agent::system_ram_gib().unwrap_or(0);
            let tier = local_tier(ram);
            let (model, ctx) = tier_spec(tier);
            println!("ram={}GiB cores={} tier={:?} local_model={} context={} threads={}",
                ram, agent::cpu_cores(), tier, model, ctx, thread_cap(agent::cpu_cores()));
            println!("api-first: cloud provider primary, local optional, no silent download");
            ExitCode::SUCCESS
        }
        Some("plan") => {
            let goal = args[1..].join(" ");
            if goal.trim().is_empty() { eprintln!("usage: hostcode ai plan <goal>"); return ExitCode::FAILURE; }
            let m = agent::Mission::plan(&goal);
            for (i, s) in m.steps.iter().enumerate() {
                println!("{}. [{:?}] {} (needs {:?})", i + 1, s.phase, s.title, s.capability);
            }
            println!("edits are staged proposals; write/terminal need trust, nothing runs silently");
            ExitCode::SUCCESS
        }
        Some("ndjson") => {
            let stdin = io::stdin();
            for line in stdin.lock().lines() {
                match line { Ok(l) => for ev in ndjson::handle(&l) { println!("{ev}"); },
                             Err(_) => return ExitCode::FAILURE }
            }
            ExitCode::SUCCESS
        }
        Some("slots") => {
            for s in slot::default_slots() {
                println!("{} kind={:?} ready={} endpoint={} key={}", s.id, s.kind, s.ready,
                    if s.endpoint.is_empty() { "-" } else { s.endpoint },
                    s.env_key.unwrap_or("-"));
            }
            println!("host-inbuilt: apna model benchmark pass par hi ready hoga, abhi khali slot");
            ExitCode::SUCCESS
        }
        Some("run") => {
            // V14 runtime dry-run: read-only gate, so write/terminal steps
            // block honestly instead of pretending to execute.
            let goal = args[1..].join(" ");
            if goal.trim().is_empty() { eprintln!("usage: hostcode ai run <goal>"); return ExitCode::FAILURE; }
            let mut rt = runtime::Runtime::new(&goal, 10);
            let state = rt.run(&TrustGate::read_only(), &CancelToken::new());
            for e in &rt.events { println!("{e}"); }
            println!("state={state:?} checkpoint={}", rt.checkpoint());
            print!("{}", rt.proof().render());
            ExitCode::SUCCESS
        }
        Some("picker") => {
            // V26: same picker state the GUI uses, honest readiness.
            let state = host_ai_api::control::ControlState::new();
            let mut picker = host_core::picker::Picker::new(state.picker_items(), 8);
            if let Some(q) = args.get(1) { picker.set_filter(q); }
            print!("{}", picker.render());
            println!("select with: hostcode ai picker <filter>; unready slots cannot be selected");
            ExitCode::SUCCESS
        }
        Some("manager") => {
            let state = host_ai_api::control::ControlState::new();
            print!("{}", state.render_manager());
            ExitCode::SUCCESS
        }
        Some("render") => {
            println!("{}", host_core::picker::probe_backend().label());
            ExitCode::SUCCESS
        }
        Some("doctor") => {
            // Preflight, no network, no secret values: is a live
            // provider call even possible from this machine?
            use host_ai_api::doctor::{Doctor, Health};
            let mut d = Doctor::new();
            match std::process::Command::new("curl").arg("--version").output() {
                Ok(o) if o.status.success() => {
                    let v = String::from_utf8_lossy(&o.stdout);
                    d.check("curl", Health::Pass,
                        v.lines().next().unwrap_or("curl present"));
                }
                _ => d.check("curl", Health::Fail,
                    "system curl not found; live provider calls impossible"),
            }
            let configured: Vec<&str> = provider::CATALOG.iter()
                .filter(|p| !p.local && provider::is_configured(p))
                .map(|p| p.id).collect();
            if configured.is_empty() {
                d.check("provider-key", Health::Warn,
                    "no cloud key in environment (names: OPENAI_API_KEY/GEMINI_API_KEY/ANTHROPIC_API_KEY/GROQ_API_KEY/OPENROUTER_API_KEY); live call not tested, nothing sent");
            } else {
                d.check("provider-key", Health::Pass,
                    &format!("key present for: {} (value never shown)", configured.join(", ")));
            }
            d.check("route", Health::Pass,
                &provider::route().iter().map(|p| p.id).collect::<Vec<_>>().join(" -> "));
            let inbuilt = slot::default_slots().into_iter()
                .find(|x| x.id == "host-inbuilt").unwrap();
            d.check("host-inbuilt", if inbuilt.ready { Health::Pass } else { Health::Warn },
                if inbuilt.ready { "ready" }
                else { "slot not ready: needs 180/180 benchmark + owner approval" });
            d.check("render", Health::Warn,
                &host_core::picker::probe_backend().label());
            d.check("gui", if cfg!(target_os = "linux") { Health::Pass } else { Health::Warn },
                host_core::gui::gui_backend_label());
            print!("{}", d.report());
            if d.healthy() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Some("toolloop") => {
            // V26 live model-driven tool execution. Fail-closed:
            // needs --trust, key from environment only (never
            // printed), writes/commands held unless --approve.
            let trusted = args.iter().any(|a| a == "--trust");
            let approve = args.iter().any(|a| a == "--approve");
            let goal = args[1..].iter()
                .filter(|a| !a.starts_with("--"))
                .cloned().collect::<Vec<_>>().join(" ");
            if goal.trim().is_empty() {
                eprintln!("usage: hostcode ai toolloop <goal> --trust [--approve]");
                return ExitCode::FAILURE;
            }
            if !trusted {
                eprintln!("blocked: workspace not trusted; pass --trust to allow model tools");
                return ExitCode::FAILURE;
            }
            use host_agent::chat::ChatConfig;
            use host_agent::sandbox::{Capabilities, Sandbox};
            use host_agent::tooloop::{run_loop, Executor, LiveTurn};
            use host_agent::transport::CurlTransport;
            let cfg = if std::env::var_os("OPENAI_API_KEY").is_some() {
                ChatConfig::openai("gpt-4o-mini")
            } else if std::env::var_os("GEMINI_API_KEY").is_some() {
                ChatConfig::gemini("gemini-2.0-flash")
            } else if std::env::var_os("ANTHROPIC_API_KEY").is_some() {
                ChatConfig::anthropic("claude-3-5-haiku-latest")
            } else {
                eprintln!("no provider key in environment (OPENAI_API_KEY/GEMINI_API_KEY/ANTHROPIC_API_KEY); nothing sent");
                return ExitCode::FAILURE;
            };
            let sandbox = match Sandbox::new(".", true, Capabilities { read: true, write: true, run: true }) {
                Ok(s) => s,
                Err(e) => { eprintln!("error: {e}"); return ExitCode::FAILURE; }
            };
            let approver = |summary: &str| {
                println!("approval {}: {summary}", if approve { "granted by --approve" } else { "held (pass --approve to allow)" });
                approve
            };
            let mut executor = Executor::new(sandbox, &approver);
            let mut live = LiveTurn { transport: CurlTransport::new(true), cfg };
            let cancel = std::sync::atomic::AtomicBool::new(false);
            let report = run_loop(&mut live, &mut executor, &goal, 12, &cancel);
            for e in &report.events { println!("{e}"); }
            println!("state={:?} steps={} checkpoint={}", report.state, report.steps, executor.checkpoint());
            if !report.final_text.is_empty() { println!("{}", redact_secrets(&report.final_text)); }
            ExitCode::SUCCESS
        }
        _ => { eprintln!("usage: hostcode ai providers|models|plan <goal>|run <goal>|ndjson|slots|picker|manager|render|doctor|toolloop <goal> --trust [--approve]"); ExitCode::FAILURE }
    }
}
