# HostCode — Native Rust Code Editor (No Electron, Zero Telemetry)

**A fast, native code editor written in Rust — no Electron, no Node, zero telemetry, fail-closed by design.**

HostCode is the HOST AI code editor by ViBAAN: a clean-room, open-source text editor and terminal editor core, built from scratch in pure Rust with zero dependencies.

HostCode is built from scratch in the Host style: fast, light, fail-closed on
safety, and zero telemetry. It is inspired by the idea of a Rust-native editor,
but contains no copied code from any existing editor project.

## Status: v0.26.9 (latest release); V26 notes below

V26 adds **live model tool execution** (`hostcode ai toolloop <goal> --trust [--approve]`): the model proposes tool calls, the host disposes — sandbox-gated reads, writes staged and commands held for owner approval, unknown tools denied, bounded steps, idempotency keys so a resumed run never replays a write or command. Keys come from the environment only and reach system curl on stdin, never argv or logs. Honest label: the loop is proven with scripted/fake transports in tests; a live provider call needs your own API key and is not claimed as tested. V26 also wires **one picker/manager state** (keyboard, mouse click, wheel, filter; fail-closed slot selection) behind `hostcode ai picker|manager` and the X11 window's new mouse handling, reports the **render backend honestly** (`hostcode ai render`: CPU fallback with reason, GPU candidate-only, never claimed), and adds a **Windows/macOS/Linux CI matrix** that builds, tests, CLI-smokes and uploads the binary on all three OSes. Honest label: the graphical window is X11/Linux; on Windows/macOS the workbench shell is the interface until a native window backend is built and verified on hardware.

The Rust desktop GUI also includes the agent chat panel with per-workspace saved session history, tabbed file editing, a trust-gated terminal, and a **Browser / Research** workspace (`Ctrl+6`). Chat archives are bounded, secret-redacted, and stored with private file permissions. The Agents Hub lets users add custom OpenAI-compatible HTTPS APIs by name, endpoint, model, and API-key environment-variable name; secrets remain in the user's environment and are never saved in HostCode settings. Custom endpoints remain subject to workspace trust and transport host validation. Search uses DuckDuckGo's public HTML results; `web_search` and `open_page` are available to the bounded Tool Loop. Page reads are text-only (no scripts or redirects), HTTPS-only, limited to public IP addresses and 1 MiB per response, and require explicit workspace trust. Search results and opened pages keep their source URLs visible. The cross-platform release workflow already packages the GUI and CLI into downloadable Windows, macOS, and Linux installers/archives.

V25 adds **manager dashboard summary**: Manager dashboard: one honest summary of missions, board, gate holds and health for the owner. Honest label: tested module, live GUI/model wiring is future work.

V24 adds **doctor diagnostics**: Doctor diagnostics: labelled health checks (pass/warn/fail) with an honest summary, never a fake all-green. Honest label: tested module, live GUI/model wiring is future work.

V23 adds **release packager**: Release packager: version parsing, honest release notes and a pre-release checklist that fails closed. Honest label: tested module, live GUI/model wiring is future work.

V22 adds **plugin registry**: Plugin registry: manifest validation with trust gates; untrusted workspaces cannot enable plugins. Honest label: tested module, live GUI/model wiring is future work.

V21 adds **session memory notes**: Session memory: organised notes with search; secret-looking notes are refused, never stored. Honest label: tested module, live GUI/model wiring is future work.

V20 adds **approval gate policy**: Approval gate: read-only work allowed, writes held for approval, payment/secret/publish always held, unknown denied. Honest label: tested module, live GUI/model wiring is future work.

V19 adds **task board, no loop**: Task board: tasks stay open until verified solved; only one active round at a time, never a loop. Honest label: tested module, live GUI/model wiring is future work.

V18 adds **context packer with budget**: Context packer: priority items packed under a hard character budget, secrets redacted before anything leaves. Honest label: tested module, live GUI/model wiring is future work.

V17 adds **staged diff review**: Staged diff review: parse unified diffs, count hunks, reject malformed or oversized patches before apply. Honest label: tested module, live GUI/model wiring is future work.

V16 adds **browser verification gate**: Browser verification gate: a pass needs real evidence (page, console, network); missing evidence fails closed. Honest label: tested module, live GUI/model wiring is future work.

V15 adds **manager and bounded parallel teams**: Manager allocates missions to teams (at least two agents per team), bounded parallel slots, no auto-start of the next round. Honest label: tested module, live GUI/model wiring is future work.

V14 adds the **agent runtime** (`hostcode ai run <goal>`): bounded
step budget, cancel token checked every step, checkpoint/resume
without replaying finished steps, event log and an honest proof
card. The CLI runs read-only, so write/terminal steps block instead
of pretending to execute. Honest label: runtime skeleton is real
and tested; live model-driven tool execution is future work.

### What V13 adds

V13 adds the **inbuilt model slot** (`hostcode ai slots`): Host's own
model gets a reserved slot that stays not-ready until its benchmark
passes — no fake model claim. Slot picking is fail-closed (offline
never picks cloud, pinned unready slot rejected, local endpoints
loopback-only). V11 live HTTPS transport and V12 sandboxed agent
tools are included. Honest label: no live cloud call tested yet,
GUI model picker and manager view are future work.

### What V10 adds

V10 adds the **agent pane** to the workbench (fourth pane, focus
cycling, secret-redacted capped lines; the X11 window draws the same
frame) and a headless **NDJSON agent API** (`hostcode ai ndjson`:
`ping` / `providers` / `models` / `plan` commands in, event lines
out, unknown commands fail closed) so any frontend can drive the
same agent core. Honest label: still no live provider call claimed;
transport injection + fake-transport tests are the proof today.

### What V9 adds

V9 wires the agent core: a **provider catalog + router** (OpenAI,
Gemini, Anthropic, Groq, OpenRouter via official HTTPS APIs with the
user's own environment keys, Ollama local as offline fallback;
configured cloud first, unconfigured skipped, never faked), request
builders + response parsing per provider, a **mission loop**
(Plan -> Tool -> Verify -> Review, verification cannot be skipped),
**staged edit proposals** (diff shown, applied only on approval +
write trust), proof cards, a bounded mission queue, and hardware
probing for local-model sizing. CLI: `hostcode ai providers`,
`hostcode ai models`, `hostcode ai plan <goal>`. Honest label: the
HTTP transport is injected and tested with a fake; no live provider
call is claimed yet.

### What V8 adds

V8 starts the **API-first agent foundation**: a new zero-dependency
`host-ai-api` crate with provider/tool traits, a fail-closed trust gate
(read/write/terminal/network), hidden secret strings (environment only,
secrets in config rejected), cancellation, streaming events, secret
redaction, and local-model sizing by system RAM (under 8 GiB API-only,
8-15 GiB small 1.5B-3B, 16-31 GiB medium 7B, 32 GiB+ large; threads
capped at half the cores so the laptop is never overloaded). Cloud/API
models are the primary path; a local model is optional. Honest label:
foundation traits only — no provider is wired up yet, that is V9.

### What V7 adds

V7 adds a **command palette** (fuzzy subsequence ranking over every
HostCode command — `hostcode palette gto` finds Go to Definition),
**git status** (`hostcode git status --trust`: branch, ahead/behind,
staged/modified/untracked counts, per-file states; fail-closed
without trust, no shell), and clearer LSP startup failures (the
server's last stderr line, secret-redacted, is shown when it dies —
found by testing against a missing rust-analyzer component).

### What V6 adds

V6 adds a **native graphical window**: HostCode speaks the X11 protocol
directly (original zero-dependency client, MIT-MAGIC-COOKIE auth from
`~/.Xauthority`), draws the workbench (explorer / editor / terminal /
status bar) in a real window, and edits with the keyboard — arrows,
Backspace/Delete, Home/End, Ctrl+S save, Ctrl+Q / Esc quit, window
resize redraws, WM close button honoured. Honest label: Linux/X11
(or XWayland) today; the frame is text-rendered with the X core font,
not a GPU UI. `hostcode gui [file...]`, `hostcode gui --self-test`
maps + draws + verifies zero X errors (CI proof under Xvfb).

### What V5 adds

V5 added a split-view workbench shell (explorer / editor / terminal /
status bar) and an extension API with trust gates on top of V4.



- **Workbench shell**: split views — file explorer, tabbed editor,
  terminal pane and status bar in one frame; focus cycling and pane
  toggles; terminal output capped and secret-redacted.
- **Extension API with trust gates**: `hostcode-ext` manifests declare
  permissions (`fs.read`, `fs.write`, `terminal`); activation and every
  capability are blocked in an untrusted workspace, undeclared
  permissions are denied, `network` is never granted, unknown
  permissions/keys reject the manifest.
- **CLI**: `hostcode workbench [file...]`,
  `hostcode ext check <manifest> [--trust]`.

### What V4 adds

- **LSP client**: original zero-dependency JSON value + JSON-RPC framing,
  `initialize` / `didOpen` / hover / definition / completion requests,
  `publishDiagnostics` parsing with secret-redacted messages.
- **Sandboxed server launch, fail-closed**: a language server never starts
  in an untrusted workspace; `--trust` is explicit per invocation, no
  shell interpolation, message size capped at 16 MiB.
- **CLI**: `hostcode lsp <file> [line col] --trust -- <server...>` prints
  diagnostics, hover text, definition targets and completions.

### What V3 adds

- **Syntax highlighting**: original zero-dependency tokenizer (comments,
  strings, numbers, keywords, types, function calls) for Rust, Python,
  JavaScript/TypeScript and Markdown, painted in the configured theme.
- **Integrated terminal, fail-closed**: `hostcode run -- <cmd>` is blocked
  until trust is explicitly granted with `--trust`; no shell interpolation,
  output capped and secret-redacted.
- **Project-wide search**: literal search across the workspace tree,
  binary/oversized files skipped, snippets secret-redacted.

### What V2 adds

- **File explorer**: deterministic workspace tree; `.git`/`target`/
  `node_modules` skipped, symlinks never followed out of the tree,
  depth/entry caps so huge folders cannot hang the editor.
- **Tabs / multi-buffer sessions**: several files open at once, each with
  its own cursor, undo history and dirty flag; reopening a file switches
  to its tab; closing a tab with unsaved edits is refused unless forced.
- **Config**: `.hostcode` file (`theme`, `tab_width`, `line_numbers`,
  `word_wrap`, `show_hidden`); unknown keys warn instead of silently
  doing nothing.
- **Themes**: `host-dark`, `host-light`, `mono` (mono emits no colour).

### What V1 does

- **Buffer engine** (`host-core`): line-based document, Unicode-safe character
  cursor, insert/delete with line join/split, undo/redo (200-step history),
  find-all and replace-all, document stats.
- **Workspace trust, fail-closed**: a workspace starts untrusted; execution
  style actions stay blocked until the user grants trust.
- **Path guard**: workspace-relative paths are resolved inside the root;
  absolute paths and `..` escapes are rejected.
- **Secret redaction**: common secret shapes (password and api-key
  assignments, bearer tokens, known token prefixes) are scrubbed before
  text reaches logs.
- **CLI editor** (`host-app`, binary `hostcode`): view a file with line
  numbers, edit interactively, check file stats.
- **Zero dependencies**: pure `std` Rust. Nothing to download, nothing phoning
  home.

### Usage

```sh
cargo run --release -- path/to/file.rs        # view with line numbers
cargo run --release -- edit path/to/file.rs   # interactive editor
cargo run --release -- session a.rs b.rs      # multi-buffer tabs
cargo run --release -- explore .              # workspace file tree
cargo run --release -- config                 # effective config
cargo run --release -- highlight src/main.rs  # syntax-highlighted view
cargo run --release -- search TODO .          # project-wide search
cargo run --release -- run --trust -- cargo test  # trusted terminal
cargo run --release -- lsp src/main.rs 1 4 --trust -- rust-analyzer  # LSP session
cargo run --release -- workbench src/main.rs  # split-view shell
cargo run --release -- ext check hostcode-ext --trust  # extension gate check
cargo run --release -- check path/to/file.rs  # lines / words / chars
cargo run --release -- --version
```

Interactive commands: `show`, `insert <text>`, `newline`, `backspace`,
`goto <line> <col>`, `find <text>`, `replace <old> <new>`, `undo`, `redo`,
`save`, `quit`.

### Tests

```sh
cargo test
```

## Roadmap

- **V2** — file explorer, tabs, multi-buffer sessions, config and themes. ✅ shipped (0.2.0)
- **V3** — syntax highlighting, integrated terminal, project-wide search. ✅ shipped (0.3.0)
- **V4** — LSP client (diagnostics, hover, go-to-definition, completion) with trust-gated servers. ✅ shipped (0.4.0)
- **V5** — workbench shell (split views), extension API with trust gates. ✅ shipped (0.5.0)
- **Next** — native graphical window on the same shell core; not claimed yet.

Each version ships only when its tests pass; claims in this README describe
only what is implemented and verified.

## Design principles

- Rust first, minimal dependencies, low memory.
- Fail-closed: doubt means block and ask, never silently allow.
- Secrets never reach logs, reports, or the network.
- No telemetry, no accounts, no tracking.

## License

MIT — see [LICENSE](LICENSE). Copyright © 2026 ViBAAN.

## FAQ

**Is HostCode a VS Code fork?** No. Clean-room, written from scratch in Rust.
No code is copied from VS Code, rscode, or any existing editor.

**Does this Rust code editor need Electron or Node?** No. HostCode is a native
Rust binary using only the standard library.

**Does it send telemetry?** No telemetry, no accounts, no tracking.

**What works today?** V5 (0.5.0): buffer engine, undo/redo, find/replace,
fail-closed workspace trust, path guard, secret redaction, CLI editor,
file explorer, multi-buffer tab sessions, config, themes, syntax
highlighting, trust-gated terminal, project-wide search, an LSP client
with trust-gated server launch, a split-view workbench shell and an
extension API with trust gates. A native graphical window is future
work — see the roadmap above.


## More open-source projects by ViBAAN

- [HostNavik](https://github.com/xvibaan/hostnavik) — Rust headless AI browser without Chromium
- [apikhoj](https://github.com/xvibaan/apikhoj) — offline Rust CLI to search public APIs
- [sansgloss](https://github.com/xvibaan/sansgloss) — Rust scanner for AI-generated-looking UI
- [kerfwell](https://github.com/xvibaan/kerfwell) — design-polish skill + Rust UI checker
- [RozgarAI](https://github.com/xvibaan/rozgarai) — self-earning agent experiment, paper mode only
- [HOST AI Hinglish Model](https://github.com/xvibaan/host-ai-hinglish-model) — small offline Hinglish LLM experiment

Built in the open as part of HOST AI. Honest status over hype: if a project is staging, paper-mode, or not production-ready, its README says so.

---

[![Release](https://img.shields.io/github/v/release/xvibaan/hostcode)](https://github.com/xvibaan/hostcode/releases/latest) [![Downloads](https://img.shields.io/github/downloads/xvibaan/hostcode/total)](https://github.com/xvibaan/hostcode/releases) [![CI](https://github.com/xvibaan/hostcode/actions/workflows/ci.yml/badge.svg)](https://github.com/xvibaan/hostcode/actions/workflows/ci.yml) [![License](https://img.shields.io/github/license/xvibaan/hostcode)](LICENSE)

## Download HostCode (one click, every PC type)

| Platform | Installer | Portable |
|---|---|---|
| Windows 64-bit (x64) | [MSI](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-windows-x64.msi) | [zip](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-windows-x64.zip) |
| Windows 32-bit (x86) | [MSI](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-windows-x86.msi) | [zip](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-windows-x86.zip) |
| Windows ARM64 | [MSI](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-windows-arm64.msi) | [zip](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-windows-arm64.zip) |
| macOS Apple Silicon (ARM64) | [DMG](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-macos-arm64.dmg) | [tar.gz](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-macos-arm64.tar.gz) |
| macOS Intel (64-bit) | [DMG](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-macos-x64.dmg) | [tar.gz](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-macos-x64.tar.gz) |
| Linux 64-bit (x64) | [.deb](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-linux-x64.deb) | [tar.gz](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-linux-x64.tar.gz) |
| Linux 32-bit (x86) | [.deb](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-linux-x86.deb) | [tar.gz](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-linux-x86.tar.gz) |
| Linux ARM64 | [.deb](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-linux-arm64.deb) | [tar.gz](https://github.com/xvibaan/hostcode/releases/latest/download/HostCode-0.26.9-linux-arm64.tar.gz) |

All versions and SHA-256 checksums: [GitHub Releases](https://github.com/xvibaan/hostcode/releases/latest). macOS has no 32-bit build — Apple dropped 32-bit apps in macOS Catalina.

**Keywords:** Rust code editor, native text editor, cross-platform IDE, LSP client, integrated terminal, syntax highlighting, file explorer, command palette, AI coding agent, no Electron, zero telemetry, Windows editor, macOS editor, Linux editor, 32-bit and 64-bit.

If HostCode is useful to you, starring the repo helps other developers discover it. Issues and pull requests are welcome.
