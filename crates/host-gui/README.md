# `host-gui` (`hostcode-gui`)

Isolated native Windows, macOS, and Linux desktop window crate for HostCode, built with `eframe`/`egui` (`wgpu`) and `tokio`.

All external GUI and async dependencies live exclusively inside `crates/host-gui/Cargo.toml` so `host-core`, `host-app`, `host-ai-api`, and `host-agent` remain zero-dependency.

## Highlights

- Native GPU rendering (`DX12`/`Vulkan` on Windows, `Metal` on macOS, `Vulkan` over Wayland/X11 on Linux)
- Integrated macOS full-size content view top bar (74px traffic-light inset) and native window chrome on Windows and Linux (with Wayland/X11 `app_id = com.hostcode.HostCode`)
- Collapsible sidebar (`Files`, `Sessions`, `Slots`), multi-tab code editor, async agent stream, and status bar
- Persisted layout settings (`layout.json` stored in the OS config directory / Linux XDG config dir)
- Reserved, disabled **Desktop Control** slot (`src/desktop_control/mod.rs` + `--features desktop-control`) with zero OS automation, capture, input injection, or permission prompts

## Keyboard Shortcuts

- `Cmd/Ctrl + B` — Toggle sidebar
- `Cmd/Ctrl + Shift + D` — Toggle reserved Desktop Control drawer
- `Cmd/Ctrl + 1` / `2` / `3` — Switch workspace mode (`Split`, `Editor`, `Agent`)
- `Cmd/Ctrl + N` — New editor tab
- `Cmd/Ctrl + W` — Close active editor tab
- `Cmd/Ctrl + S` — Mark active buffer saved (in-memory)

## Prerequisites

- **Windows:** Rust (`rustup`, MSVC target) + Visual Studio Build Tools (C++ workload).
- **macOS:** Rust (`rustup`) + Xcode Command Line Tools (`xcode-select --install`).
- **Linux:** Rust (`rustup`), Vulkan GPU driver (Mesa/AMD/Intel or NVIDIA), `pkg-config`, and Wayland/X11/XKB dev headers:
  - Debian/Ubuntu: `sudo apt install pkg-config libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libvulkan-dev`
  - Fedora: `sudo dnf install pkgconf-pkg-config libxkbcommon-devel wayland-devel libX11-devel libXcursor-devel libXrandr-devel libXi-devel vulkan-loader-devel`
  - Arch: `sudo pacman -S pkgconf libxkbcommon wayland libx11 libxcursor libxrandr libxi vulkan-icd-loader`

## Run from Repo Root

```bash
cargo check --workspace
cargo check -p host-gui
cargo check -p host-gui --features desktop-control
cargo run -p host-gui
cargo build --release -p host-gui
```
