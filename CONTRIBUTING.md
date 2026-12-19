# Contributing to HostCode

Thanks for your interest in HostCode, a fast native Rust code editor for Windows, macOS and Linux.

## Quick start

```sh
git clone https://github.com/xvibaan/hostcode.git
cd hostcode
cargo build --release -p host-app -p host-gui
cargo test --workspace
```

## Ways to help

- Report bugs with your OS, architecture (32-bit/64-bit/ARM64) and HostCode version.
- Suggest features in GitHub Issues.
- Send pull requests: keep changes small, run `cargo fmt` and `cargo test --workspace`, and describe what you verified.
- Improve docs, packaging (MSI/DMG/.deb) and translations.

## Principles

Rust first, no Electron, zero telemetry, fail-closed security. Claims in docs must match implemented, tested behavior.

By contributing you agree your work is licensed under the MIT License.
