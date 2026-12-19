# `host-gui` (`hostcode-gui`)

Isolated native Windows and macOS desktop window crate for HostCode, built with `eframe`/`egui` (`wgpu`) and `tokio`.

This crate is intentionally separate from the existing zero-dependency crates (`host-core`, `host-app`, `host-ai-api`, `host-agent`). Its external dependencies are declared only in this crate's `Cargo.toml`.

## Run

From the repository root:

```bash
cargo run -p host-gui
```

Windows (PowerShell):

```powershell
$env:RUST_LOG = "host_gui=debug"
cargo run -p host-gui
```

## Desktop control status

Reserved and disabled. The UI includes a placeholder drawer and a stub provider only. No screen capture, input injection, or OS automation is implemented, and the `desktop-control` feature is off by default.
