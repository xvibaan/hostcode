# HostCode GUI — Windows Server 2019 RDP Software Rendering (Mesa3D `llvmpipe`)

This guide explains how to build, assemble, launch, and verify the HostCode native GUI (`hostcode-gui.exe`) on **Windows Server 2019 accessed over RDP with no GPU**, using **Mesa3D `llvmpipe`** via `eframe::Renderer::Glow`, while preserving full hardware GPU acceleration (`wgpu` DX12/Vulkan) on machines that have a GPU.

---

## 1. Exact DLL Placement Relative to `hostcode-gui.exe`

Place the two **64-bit (x64)** Mesa3D DLLs **directly in the same directory as `hostcode-gui.exe`**:

```text
<app_dir>\                        (e.g. target\release\ or C:\Program Files\HostCode\)
├── hostcode-gui.exe              HostCode native GUI binary (x64)
├── opengl32.dll                  Mesa3D WGL runtime loader (from x64\opengl32.dll)
├── libgallium_wgl.dll            Mesa3D Gallium megadriver with llvmpipe (from x64\libgallium_wgl.dll)
├── run-hostcode-software.cmd     Optional explicit software-mode launcher (CMD)
├── run-hostcode-software.ps1     Optional explicit software-mode launcher (PowerShell)
└── THIRD_PARTY_LICENSES.txt      Required third-party notices (Mesa MIT + LLVM Apache-2.0)
```

### Why these exact two DLLs and this exact location?
- **`glutin 0.32.3`** (used by `egui_glow` / `eframe 0.30.0`) links `opengl32.dll` on Windows. Because `opengl32.dll` is not in Windows `KnownDLLs`, Windows searches the **application directory** (`<app_dir>`) before `C:\Windows\System32`. Putting Mesa's `opengl32.dll` in `<app_dir>` overrides Microsoft's built-in OpenGL 1.1 GDI Generic driver without requiring Administrator privileges or modifying `System32`.
- **`libglapi.dll` is NOT needed**: Upstream Mesa removed `libglapi.dll` starting in Mesa 25.0.0 (`pal1000/mesa-dist-win` 26.3.2 ships only `opengl32.dll` + `libgallium_wgl.dll` for Desktop OpenGL).
- **`dxil.dll` is intentionally omitted**: `dxil.dll` is only used by `GLonD3D12` (which requires Windows 10 v10.0.19041.488+ — unsupported on Windows Server 2019 build 17763) and carries Microsoft's proprietary DirectX Shader Compiler license. Omitting it keeps the bundle 100% open-source and prevents `GLonD3D12` from attempting to load.
- **Why a real GPU is still used when present**: `hostcode-gui.exe` probes `wgpu::Backends::PRIMARY` (DX12 / Vulkan) first. On any machine with a hardware DX12 or Vulkan GPU, `wgpu` uses `d3d12.dll` or `vulkan-1.dll` directly and **never uses Mesa's `opengl32.dll`**.

---

## 2. Environment Variables

HostCode automatically sets `GALLIUM_DRIVER=llvmpipe` and `LIBGL_ALWAYS_SOFTWARE=1` in-process before initializing `glow` whenever it detects `opengl32.dll` + `libgallium_wgl.dll` next to `hostcode-gui.exe` and no hardware GPU is found. You can also set them explicitly (or use `run-hostcode-software.cmd`):

| Variable | Value | Purpose |
| :--- | :--- | :--- |
| `HOSTCODE_RENDERER` | `auto` (default) | Tries hardware `wgpu` -> Mesa `llvmpipe` (`glow`, when DLLs exist) -> `wgpu-cpu` (WARP) -> system `glow` -> `terminal`. |
| `HOSTCODE_RENDERER` | `llvmpipe` / `mesa` / `software` | Skips GPU/WARP probing and forces `glow` with `GALLIUM_DRIVER=llvmpipe`. |
| `HOSTCODE_RENDERER` | `wgpu` / `gpu` | Forces hardware `wgpu` (DX12/Vulkan). |
| `HOSTCODE_RENDERER` | `cpu` / `warp` | Forces `wgpu` CPU fallback adapter (WARP on Win10/11/Server 2022+). |
| `HOSTCODE_RENDERER` | `glow` / `opengl` | Forces `glow` without modifying `GALLIUM_DRIVER`. |
| `HOSTCODE_RENDERER` | `terminal` | Opens the zero-GPU terminal workbench directly. |
| `GALLIUM_DRIVER` | `llvmpipe` | Instructs Mesa's `libgallium_wgl.dll` to use the LLVM-JIT CPU rasterizer. |
| `LIBGL_ALWAYS_SOFTWARE` | `1` | Reinforces Mesa software rasterization. |
| `LP_NUM_THREADS` | e.g. `4` (optional) | Caps llvmpipe rasterizer threads. Recommended on shared multi-user Windows Server 2019 RDSH hosts so one session does not saturate all vCPUs. |
| `RUST_LOG` | `hostcode_gui=info` | Controls console diagnostic logging (`hostcode_gui=debug,egui_glow=info` for deep troubleshooting). |

---

## 3. Build & Bundle Assembly Instructions (Windows)

### Step A — Build `hostcode-gui.exe`
From the repository root (works with either `x86_64-pc-windows-msvc` or `x86_64-pc-windows-gnu`):

```powershell
cargo check --workspace --locked
cargo test --workspace --locked
cargo build --release -p host-gui --locked
```

This produces `target\release\hostcode-gui.exe`.

### Step B — Fetch & Verify Pinned Mesa3D 26.3.2 (`llvmpipe`)
Requires 7-Zip (`7z.exe`) to extract `.7z` archives (Windows Server 2019 does not ship a built-in `.7z` extractor).

**Online (downloads pinned `26.3.2` from GitHub and verifies SHA-256 fail-closed):**

```powershell
powershell -ExecutionPolicy Bypass -File packaging\windows\fetch-mesa-llvmpipe.ps1 -OutDir target\release
```

- Default flavor is **`mingw`** (`mesa3d-26.3.2-release-mingw.7z`, SHA-256 `51c13c9c6fa0226d89141ccd6745a1352733fee6ecbcb99699599de64f49cbd7`) — requires **no** Microsoft Visual C++ Redistributable on Windows Server 2019.
- Optional **`-Flavor msvc`** (`mesa3d-26.3.2-release-msvc.7z`, SHA-256 `c84f03ab5732298821e9d72c9d459f5301a1f1a98ce9a195f0e5fabfc8056d08`) — requires VC++ 2015–2022 x64 Redistributable.

**Air-gapped / offline Windows Server 2019:**
Download `mesa3d-26.3.2-release-mingw.7z` on another machine, copy it to the server, and run:

```powershell
powershell -ExecutionPolicy Bypass -File packaging\windows\fetch-mesa-llvmpipe.ps1 `
  -OutDir target\release `
  -ArchivePath C:\offline\mesa3d-26.3.2-release-mingw.7z
```

### Step C — Launch HostCode
- **Automatic mode (recommended):**
  ```powershell
  .\target\release\hostcode-gui.exe
  ```
- **Explicit software mode (CMD or PowerShell):**
  ```cmd
  target\release\run-hostcode-software.cmd
  ```
  or with thread cap and verbose logs:
  ```powershell
  powershell -ExecutionPolicy Bypass -File target\release\run-hostcode-software.ps1 -Threads 4 -VerboseLog
  ```

---

## 4. Step-by-Step Test Checklist (Windows Server 2019 over RDP, No GPU)

Run through each check in order inside an RDP session (`mstsc.exe`) connected to a Windows Server 2019 host with no physical or virtual GPU:

1. **Confirm the test environment has no GPU:**
   - Open PowerShell inside the RDP session and run:
     ```powershell
     Get-CimInstance Win32_VideoController | Select-Object Name, DriverVersion
     [System.Environment]::OSVersion.Version
     ```
   - Expected: OS build `10.0.17763` (Windows Server 2019) and `Microsoft Basic Display Adapter` / `Microsoft Remote Display Adapter` (no NVIDIA/AMD/Intel GPU).

2. **Verify DLLs are in place next to `hostcode-gui.exe`:**
   ```powershell
   Get-ChildItem target\release\hostcode-gui.exe, target\release\opengl32.dll, target\release\libgallium_wgl.dll
   ```
   - Expected: All three files exist in the exact same directory.

3. **Test automatic fallback (no environment variables set):**
   ```powershell
   Remove-Item Env:HOSTCODE_RENDERER, Env:GALLIUM_DRIVER, Env:LIBGL_ALWAYS_SOFTWARE -ErrorAction SilentlyContinue
   .\target\release\hostcode-gui.exe
   ```
   - Expected: No black-window flash, no crash, no terminal fallback; the full native HostCode GUI window opens cleanly.

4. **Confirm `llvmpipe` software rendering is actually active (3 independent checks):**
   - **Check A — In-app status bar:** Look at the bottom-right corner of the HostCode window. It must display:
     `Windows · OpenGL (llvmpipe · Software)`
   - **Check B — Startup log file:** Open `%LOCALAPPDATA%\hostcode\HostCode\data\hostcode-gui.log` and confirm lines similar to:
     ```text
     detected bundled Mesa3D OpenGL DLLs (opengl32.dll + libgallium_wgl.dll)
     no hardware wgpu GPU adapter found; skipping wgpu-gpu for software fallback
     attempting glow-llvmpipe (GALLIUM_DRIVER=llvmpipe, LIBGL_ALWAYS_SOFTWARE=1)
     active renderer: glow | GL_VENDOR="Mesa" | GL_RENDERER="llvmpipe (LLVM ..., 256 bits)" | GL_VERSION="4.5 (Compatibility Profile) Mesa 26.3.2" | software=true
     ```
   - **Check C — Loaded DLL modules in the running process:** While HostCode is open, run in a second PowerShell window:
     ```powershell
     (Get-Process hostcode-gui).Modules |
       Where-Object { $_.ModuleName -match 'opengl32|gallium' } |
       Select-Object ModuleName, FileName
     ```
     Expected: Both `opengl32.dll` and `libgallium_wgl.dll` point to your `<app_dir>` path — **not** `C:\Windows\System32\opengl32.dll`.

5. **Interactive UI smoke test over RDP:**
   - Open a file from the left sidebar (`Ctrl+O` or click a file), type text, save (`Ctrl+S`), toggle sidebar (`Ctrl+B`), toggle terminal (`Ctrl+J`), resize the window, and minimize/restore it.
   - Disconnect the RDP session and reconnect; verify the window repaints cleanly without crashing.

6. **Test explicit software launcher & thread cap:**
   - Close HostCode and run `run-hostcode-software.ps1 -Threads 4`.
   - Confirm window opens and Task Manager CPU usage stays bounded during continuous scrolling/resizing.

7. **Test real-GPU non-regression (on a Windows machine WITH a GPU):**
   - Copy the exact same folder (including `opengl32.dll` and `libgallium_wgl.dll`) to a Windows desktop/laptop with an NVIDIA, AMD, or Intel GPU.
   - Launch `hostcode-gui.exe` directly with no env vars.
   - Expected: Bottom-right status bar shows `Windows · Dx12 (<GPU Name>)` or `Windows · Vulkan (<GPU Name>)` — **not** `llvmpipe`.

---

## 5. Expected Performance Caveats on `llvmpipe` + RDP

- **Idle CPU is near 0%:** `egui` / `eframe` is reactive (it only repaints on input events, cursor blinks, or background runtime events), so an idle editor window consumes negligible CPU.
- **Active typing & scrolling:** Typical 2D editor UI repaints on `llvmpipe` (x64 with SSE/AVX2) take ~5–20 ms per frame at 1080p — responsive for coding, file browsing, and agent chat.
- **Window resizing & large viewports:** Rapidly dragging the window border at 4K or high DPI will spike CPU usage across worker threads and feel noticeably choppier than a hardware GPU (expect 15–30 FPS during continuous resize, plus RDP frame compression latency).
- **Multi-user RDSH servers:** By default, `llvmpipe` spawns one rasterizer thread per logical CPU core. On shared Windows Server 2019 RDSH boxes, set `LP_NUM_THREADS=4` (or use `run-hostcode-software.ps1 -Threads 4`) to prevent a single user's window resize from starving other sessions.
- **First-frame warm-up:** The very first frame compiles `egui_glow`'s GLSL shaders via LLVM JIT (~100–300 ms one-time startup cost).
