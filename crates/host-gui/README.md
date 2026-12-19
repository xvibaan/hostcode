# `host-gui` (`hostcode-gui`)

Native Windows, macOS, and Linux desktop GUI crate for HostCode, built with `eframe`/`egui` (`wgpu`) and `tokio`, wired directly to `host-core`, `host-ai-api`, and `host-agent`.

All external GUI and async dependencies live exclusively inside `crates/host-gui/Cargo.toml` so `host-core`, `host-app`, `host-ai-api`, and `host-agent` remain strictly zero-dependency.

## Highlights
- **Disk-backed Code Editor**: Open files from disk or the workspace explorer (`host-core::explorer`), edit with live dirty/modified tracking, atomic Save (`Cmd/Ctrl+S`), Save As (`Cmd/Ctrl+Shift+S`), Reload, unsaved-changes close guard, and cross-platform path handling.
- **Real Agent Panel**: Wired to `host-agent` (`chat`, `tooloop`, `sandbox`, `CurlTransport`) and `host-ai-api` (`runtime::Runtime`), supporting offline Mission Plan runs, live Chat, and sandboxed Tool Loop with explicit workspace trust and cancellation.
- **Trust-Gated Terminal Panel**: Backed by `host-core::terminal::run_in_workspace` (fail-closed when untrusted, safe tokenized execution with no shell interpolation, 64 KiB output cap, secret redaction, and command history).
- **Agents Control Center**: Full GUI over `host-ai-api` (`ControlState` model slots & offline mode, `Manager` bounded parallel teams & missions, `Board` verification-gated tasks, `Doctor` live preflight checks, and `Memory` secret-refusing notes).
- **Downloads Hub**: Hardware-tiered local model recommendations (`host_ai_api::local_tier`), explicit user-initiated Ollama model pulls with NDJSON progress streaming, direct HTTPS downloads via `curl` with live progress, cancellation, atomic `.part` finalize, and pure-Rust SHA-256 verification.
- **Desktop Control OFF by default**: Reserved, disabled slot (`src/desktop_control/mod.rs` + `--features desktop-control`) with zero OS automation, capture, input injection, or permission prompts.

## Keyboard Shortcuts
- `Cmd/Ctrl + B` — Toggle sidebar
- `Cmd/Ctrl + J` — Toggle integrated terminal panel
- `Cmd/Ctrl + Shift + D` — Toggle reserved Desktop Control drawer (disabled)
- `Cmd/Ctrl + 1` / `2` / `3` / `4` / `5` — Switch workspace mode (`Split`, `Editor`, `Agent`, `Agents Hub`, `Downloads`)
- `Cmd/Ctrl + N` — New untitled editor tab
- `Cmd/Ctrl + O` — Open file from disk
- `Cmd/Ctrl + W` — Close active editor tab (prompts if unsaved)
- `Cmd/Ctrl + S` — Save active tab to disk (opens Save As if untitled)
- `Cmd/Ctrl + Shift + S` — Save active tab As

## Prerequisites
- **Windows:** Rust (`rustup`, MSVC target) + Visual Studio Build Tools (C++ workload).
- **macOS:** Rust (`rustup`) + Xcode Command Line Tools (`xcode-select --install`).
- **Linux:** Rust (`rustup`), Vulkan GPU driver (Mesa/AMD/Intel or NVIDIA), `pkg-config`, and Wayland/X11/XKB dev headers:
  - Debian/Ubuntu: `sudo apt install pkg-config libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libvulkan-dev`
  - Fedora: `sudo dnf install pkgconf-pkg-config libxkbcommon-devel wayland-devel libX11-devel libXcursor-devel libXrandr-devel libXi-devel vulkan-loader-devel`
  - Arch: `sudo pacman -S pkgconf libxkbcommon wayland libx11 libxcursor libxrandr libxi vulkan-icd-loader`

## Run from Repo Root

```bash
cargo build --workspace --locked
cargo test --workspace --locked
cargo check -p host-gui --locked
cargo check -p host-gui --features desktop-control --locked
cargo run -p host-gui -- README.md
cargo build --workspace --release --locked
```
