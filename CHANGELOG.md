# Changelog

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
