# HostCode

**HOST AI code editor by ViBAAN** — a clean-room code editor written in Rust.

HostCode is built from scratch in the Host style: fast, light, fail-closed on
safety, and zero telemetry. It is inspired by the idea of a Rust-native editor,
but contains no copied code from any existing editor project.

## Status: V1 (0.1.0)

V1 is the editor core plus a command-line front end. It is honest about what
it is: the foundation the later versions build on, not yet a graphical IDE.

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

- **V2** — file explorer, tabs, multi-buffer sessions, config and themes.
- **V3** — syntax highlighting, integrated terminal, project-wide search.
- **V4** — LSP client (diagnostics, go-to-definition) with sandboxed servers.
- **V5** — graphical shell, split views, extension API with trust gates.

Each version ships only when its tests pass; claims in this README describe
only what is implemented and verified.

## Design principles

- Rust first, minimal dependencies, low memory.
- Fail-closed: doubt means block and ask, never silently allow.
- Secrets never reach logs, reports, or the network.
- No telemetry, no accounts, no tracking.

## License

MIT — see [LICENSE](LICENSE). Copyright © 2026 ViBAAN.
