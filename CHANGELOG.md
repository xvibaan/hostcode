## Unreleased — post-V26 issue fixes (not yet pushed)
- CI: Windows CLI smoke now uses `hostcode.exe` (the old path would fail the Windows job), `ai doctor` added to smoke, manual `workflow_dispatch`, read-only token permissions, cancel-in-progress concurrency.
- `hostcode ai doctor`: preflight with no network and no secret values — curl presence, which provider keys are set (names only), route, inbuilt-slot readiness, render backend, GUI backend.
- GUI honesty: the X11 window path is now Linux-only in code; macOS previously fell into the Unix X11 socket path instead of the clear Unsupported error. `gui_backend_label()` states the real backend per OS.
- Render probe: Windows/macOS no longer blame a missing Linux `/dev/dri` node; the reason is that no GPU render path is built for that OS yet. Still CPU fallback everywhere, GPU never claimed.
- Inbuilt slot: readiness gate codified — 180/180 benchmark cases (60 + 120) plus owner approval, fail-closed otherwise. Slot remains not-ready.
- Transport proof: real `CurlTransport` round-trip test against a loopback HTTP server (spawn, stdin config, secret header, status split) with no provider key and no external network; skips honestly where curl is absent. A live provider call with a real key is still not claimed tested.

## 0.26.0 — V26 (2026-12-16)
- live model tool loop: model proposes tool calls, host disposes — sandbox-gated read/list/search, writes staged and commands held for owner approval, unknown tools denied, bounded steps, cancel, idempotency keys so resume never replays a write/command. `hostcode ai toolloop <goal> --trust [--approve]`, key from environment only via stdin config to system curl. Honest label: loop proven with scripted/fake transports; live provider call needs the owner's key and is not claimed tested.
- GUI picker/manager wiring: one picker state (keyboard, mouse click, wheel scroll, filter) and one control state (slot selection fail-closed, manager summary) shared by CLI and GUI. `hostcode ai picker|manager`. X11 window now handles mouse click/wheel.
- GPU/mouse honest fallback: render backend probe reports CPU fallback with the reason; GPU is candidate-only evidence, never claimed rendering. `hostcode ai render`.
- Windows/macOS/Linux CI: GitHub Actions matrix builds, tests, CLI-smokes and uploads the binary on all three OSes. Honest label: graphical window is X11/Linux; Windows/macOS use the workbench shell until a native window is built and verified.

## 0.25.0 — V25 (2026-12-16)
- manager dashboard summary: Manager dashboard: one honest summary of missions, board, gate holds and health for the owner.

## 0.24.0 — V24 (2026-12-16)
- doctor diagnostics: Doctor diagnostics: labelled health checks (pass/warn/fail) with an honest summary, never a fake all-green.

## 0.23.0 — V23 (2026-12-16)
- release packager: Release packager: version parsing, honest release notes and a pre-release checklist that fails closed.

## 0.22.0 — V22 (2026-12-16)
- plugin registry: Plugin registry: manifest validation with trust gates; untrusted workspaces cannot enable plugins.

## 0.21.0 — V21 (2026-12-16)
- session memory notes: Session memory: organised notes with search; secret-looking notes are refused, never stored.

## 0.20.0 — V20 (2026-12-16)
- approval gate policy: Approval gate: read-only work allowed, writes held for approval, payment/secret/publish always held, unknown denied.

## 0.19.0 — V19 (2026-12-16)
- task board, no loop: Task board: tasks stay open until verified solved; only one active round at a time, never a loop.

## 0.18.0 — V18 (2026-12-16)
- context packer with budget: Context packer: priority items packed under a hard character budget, secrets redacted before anything leaves.

## 0.17.0 — V17 (2026-12-16)
- staged diff review: Staged diff review: parse unified diffs, count hunks, reject malformed or oversized patches before apply.

## 0.16.0 — V16 (2026-12-16)
- browser verification gate: Browser verification gate: a pass needs real evidence (page, console, network); missing evidence fails closed.

## 0.15.0 — V15 (2026-12-16)
- manager and bounded parallel teams: Manager allocates missions to teams (at least two agents per team), bounded parallel slots, no auto-start of the next round.

## 0.14.0 — V14 (2026-12-16)
- Agent runtime: bounded budget, cancel, checkpoint/resume, proof card, `hostcode ai run` read-only dry-run.

## 0.13.0 — V13 (2026-12-16)
- Inbuilt model slot (hostcode ai slots), fail-closed picking, README sync.

# Changelog

## 0.12.0 — V12 (2026-12-16)

- Sandboxed agent tools in `host-agent`: workspace-confined read/list/
  search, staged writes (diff summary, explicit approval, atomic
  apply), allowlisted command runner (no shell, scrubbed environment,
  timeout, capped redacted output). Read/write/run are separate
  capabilities, all fail-closed without workspace trust; path escapes,
  symlink escapes and secret-looking files (.env, *.key, *.pem,
  credentials) are refused. 16 tests in the crate, all passing.

## 0.11.0 — V11 (2026-12-16)

- Live provider transport: new `host-agent` crate (zero dependencies).
  HTTPS via the system `curl` binary, workspace-trust gated, host
  allowlist, plain HTTP only to 127.0.0.1, no shell, no redirects,
  timeout/response caps. API secret read from the environment at call
  time and passed to curl on stdin — never in argv, logs or Debug.
- Chat client for OpenAI-compatible, Anthropic, Gemini and local
  Ollama shapes; bounded retry on 429/5xx only; reply extraction
  fail-closed. 11 new tests; local live-transport smoke verified.

## 0.10.0 — V10 (2026-12-16)

- Agent pane in the workbench (toggle, focus cycle, redacted lines).
- NDJSON agent API: `hostcode ai ndjson` ping/providers/models/plan,
  unknown commands fail closed.

## 0.9.0 — V9 (2026-12-16)

- Provider catalog/router: OpenAI, Gemini, Anthropic, Groq, OpenRouter
  (official HTTPS, env keys only), Ollama local fallback; request
  builders, response text extraction, injected transport.
- Mission loop Plan/Tool/Verify/Review, staged diff proposals
  (approval + write trust to apply), proof cards, bounded queue,
  RAM/core probing. CLI: `ai providers|models|plan`.

## 0.8.0 — V8 (2026-12-16)

- API-first agent foundation: new `host-ai-api` crate (zero
  dependencies) — AiProvider/ToolHandler traits, fail-closed TrustGate,
  SecretString (never printed, environment only, config secrets
  rejected), CancelToken, StreamEvent, secret redaction.
- Local-model sizing by RAM tier with thread cap (half the cores);
  API-only under 8 GiB. No provider wired yet (V9).

## 0.7.0 — V7 (2026-12-16)

- Command palette: fuzzy subsequence ranking (boundary/consecutive
  bonuses) over all commands. CLI: `palette [query]`.
- Git integration: `git status --porcelain=v1 --branch` parser
  (branch, ahead/behind, staged/modified/untracked, renames,
  conflicts), trust-gated runner, redacted paths. CLI: `git status`.
- LSP: server stderr tail captured; a server dying at startup now
  reports its reason instead of a bare connection-closed error.
  77 tests passing.

## 0.6.0 — V6 (2026-12-16)

- Native graphical window: original zero-dependency X11 protocol client
  (Unix socket, MIT-MAGIC-COOKIE-1 auth), workbench drawn in a real
  window, keyboard editing, Ctrl+S save, Ctrl+Q/Esc quit, resize
  redraw, WM_DELETE_WINDOW honoured. Linux/X11 (XWayland) label.
- CLI: `gui [file...]`, `gui --self-test` (map+draw+zero-X-error proof).
  67 tests passing; Xvfb self-test expose=yes, x-errors=0.

## 0.5.0 — V5 (2026-12-16)

- Workbench shell: split views (explorer/editor/terminal/status bar),
  focus cycling, pane toggles, capped + secret-redacted terminal pane.
  Terminal-rendered shell core; native graphical window not claimed.
- Extension API: `hostcode-ext` manifests, declared permissions,
  activation + capability checks fail-closed behind workspace trust,
  network never granted, unknown permissions reject the manifest.
- CLI: `workbench`, `ext check` commands. 62 tests passing.

## 0.4.0 — V4 (2026-12-16)

- LSP client: zero-dependency JSON + JSON-RPC framing, initialize/didOpen,
  hover, go-to-definition, completion, publishDiagnostics parsing.
- Language-server launch fail-closed behind workspace trust (`--trust`),
  no shell, 16 MiB message cap, diagnostics secret-redacted.
- CLI: `lsp` command. 51 tests passing.

## 0.3.0 — V3 (2026-12-16)

- Syntax highlighting: zero-dependency tokenizer for Rust/Python/JS/Markdown,
  theme-painted ANSI output.
- Integrated terminal: fail-closed behind workspace trust (`--trust`),
  no shell interpolation, capped + secret-redacted output.
- Project-wide search: tree walk, binary/oversized skip, redacted snippets.
- CLI: `highlight`, `search`, `run` commands. 44 tests passing.

## 0.2.0 — V2 (2026-12-16)

- File explorer: sorted workspace tree, noise dirs skipped, symlink-safe,
  depth/entry caps.
- Multi-buffer tab sessions: independent buffers, reopen switches tab,
  dirty close refused unless forced.
- Config (`.hostcode` key=value with warnings) and themes
  (`host-dark`, `host-light`, `mono`).
- CLI: `session`, `explore`, `config` commands. 31 tests passing.

## 0.1.0 — V1 (2026-12-16)

First release.

- `host-core`: buffer engine with Unicode-safe cursor, undo/redo,
  find/replace, stats.
- Fail-closed workspace trust and path-traversal guard.
- Secret redaction for logs and reports.
- `hostcode` CLI: view, interactive edit, and check modes.
- Zero third-party dependencies.
