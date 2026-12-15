# Changelog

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
