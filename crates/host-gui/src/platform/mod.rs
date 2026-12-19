use std::path::{Path, PathBuf};

use eframe::NativeOptions;
use egui::ViewportBuilder;

/// Active graphics renderer diagnostics captured once `eframe` creates the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendererDiagnostics {
    /// Short label for the status bar (e.g. "Windows · OpenGL (llvmpipe · Software)").
    pub status_label: String,
    /// Full diagnostic line written to stderr, tracing, and hostcode-gui.log.
    pub detail_line: String,
    /// True when software/CPU rasterization is active (llvmpipe, softpipe, WARP, lavapipe, etc.).
    pub is_software: bool,
}

pub fn native_options(renderer: eframe::Renderer) -> NativeOptions {
    let viewport = ViewportBuilder::default()
        .with_title("HostCode")
        .with_inner_size([1360.0, 840.0])
        .with_min_inner_size([920.0, 600.0]);

    #[cfg(target_os = "macos")]
    let viewport = viewport
        .with_titlebar_shown(false)
        .with_title_shown(false)
        .with_fullsize_content_view(true);

    #[cfg(target_os = "linux")]
    let viewport = viewport.with_app_id("com.hostcode.HostCode");

    // Windows/Linux: keep the real OS title bar and window buttons so the
    // app snaps, tiles and minimises exactly like a native app there.
    // macOS keeps its traffic lights over the full-size content view above.
    #[cfg(not(target_os = "macos"))]
    let viewport = viewport
        .with_decorations(true)
        .with_close_button(true)
        .with_minimize_button(true)
        .with_maximize_button(true)
        .with_transparent(false);

    NativeOptions {
        viewport,
        renderer,
        // Never require a GPU: RDP/VM sessions often expose only a
        // software adapter, and Required would fail window creation.
        hardware_acceleration: eframe::HardwareAcceleration::Preferred,
        ..Default::default()
    }
}

/// Hardware-GPU-only `wgpu` options restricted to primary native backends
/// (DX12 / Vulkan on Windows, Metal on macOS, Vulkan on Linux).
///
/// Keeping `wgpu::Backends::PRIMARY` ensures that on machines with a real GPU,
/// HostCode uses DX12/Vulkan directly and never touches a bundled Mesa
/// `opengl32.dll` sitting next to `hostcode-gui.exe`.
pub fn gpu_native_options() -> NativeOptions {
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};
    use eframe::wgpu;

    let mut wgpu_options = WgpuConfiguration::default();
    if let WgpuSetup::CreateNew {
        ref mut supported_backends,
        ref mut power_preference,
        ..
    } = wgpu_options.wgpu_setup
    {
        *supported_backends = wgpu::Backends::PRIMARY;
        *power_preference = wgpu::PowerPreference::HighPerformance;
    }

    let mut options = native_options(eframe::Renderer::Wgpu);
    options.wgpu_options = wgpu_options;
    options
}

/// OpenGL (`glow`) options configured for software rendering (e.g. Mesa `llvmpipe`).
///
/// `hardware_acceleration` must stay `Preferred`, never `Off`: eframe maps
/// `Off` to glutin `prefer_hardware_accelerated(Some(false))`, which on WGL
/// becomes `ACCELERATION_ARB = NO_ACCELERATION_ARB`. Mesa llvmpipe's WGL ICD
/// reports `FULL_ACCELERATION_ARB` for its pixel formats (it is a full ICD,
/// just CPU-backed), so the `Off` filter matches zero configs and eframe
/// panics with "failed to find matching configuration for creating glutin
/// config" on Windows Server 2019 RDP. `Preferred` applies no acceleration
/// filter, so Mesa's configs match; `GALLIUM_DRIVER=llvmpipe` (set by
/// [`configure_mesa_llvmpipe_env`]) is what actually pins rendering to CPU.
pub fn glow_software_native_options() -> NativeOptions {
    let mut options = native_options(eframe::Renderer::Glow);
    options.hardware_acceleration = eframe::HardwareAcceleration::Preferred;
    // Minimal framebuffer: no MSAA/depth/stencil demands that a software
    // WGL config might not offer. egui is 2D and needs none of these.
    options.multisampling = 0;
    options.depth_buffer = 0;
    options.stencil_buffer = 0;
    options
}

/// Probe whether a real hardware (non-CPU) `wgpu` adapter exists on primary
/// backends (`DX12 | VULKAN | METAL`) before creating a GUI window.
///
/// Returns `Some(AdapterInfo)` when a real GPU (discrete, integrated, or
/// virtual GPU) is available, and `None` on headless/RDP machines with no GPU
/// (or only a CPU adapter). Skipping the GPU attempt up front avoids flashing a
/// black window on Windows Server 2019 RDP.
pub async fn probe_hardware_wgpu_adapter() -> Option<eframe::wgpu::AdapterInfo> {
    use eframe::wgpu;

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..Default::default()
    });
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        })
        .await?;

    let info = adapter.get_info();
    if matches!(info.device_type, wgpu::DeviceType::Cpu)
        || looks_like_software_renderer(&info.name)
    {
        return None;
    }
    Some(info)
}

/// Returns `true` when Mesa3D's desktop OpenGL DLL pair (`opengl32.dll` and
/// `libgallium_wgl.dll`, Mesa 25.0+ / 26.3.2 layout) is present next to the
/// running executable on Windows.
pub fn has_bundled_mesa_opengl() -> bool {
    #[cfg(target_os = "windows")]
    {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let Some(dir) = exe.parent() else {
            return false;
        };
        has_mesa_dlls_in_dir(dir)
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Helper split out for cross-platform unit testing.
#[cfg(any(target_os = "windows", test))]
pub fn has_mesa_dlls_in_dir(dir: &Path) -> bool {
    dir.join("opengl32.dll").is_file() && dir.join("libgallium_wgl.dll").is_file()
}

/// Returns the directory containing the running `hostcode-gui` executable, if known.
pub fn executable_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

/// Ensure Mesa3D selects the `llvmpipe` CPU rasterizer before `glow` creates
/// its WGL/OpenGL context. Respects any values already set by the user or
/// launcher script.
pub fn configure_mesa_llvmpipe_env() {
    if std::env::var_os("GALLIUM_DRIVER").is_none() {
        std::env::set_var("GALLIUM_DRIVER", "llvmpipe");
    }
    if std::env::var_os("LIBGL_ALWAYS_SOFTWARE").is_none() {
        std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
    }
    // llvmpipe exposes OpenGL 4.5 / GLSL 450; pinning the override keeps
    // Mesa from advertising a lower compatibility profile on RDP, which
    // egui_glow's shaders would reject. Only set when unset so a user or
    // launcher override still wins.
    if std::env::var_os("MESA_GL_VERSION_OVERRIDE").is_none() {
        std::env::set_var("MESA_GL_VERSION_OVERRIDE", "4.5");
    }
    if std::env::var_os("MESA_GLSL_VERSION_OVERRIDE").is_none() {
        std::env::set_var("MESA_GLSL_VERSION_OVERRIDE", "450");
    }
}

/// Inspect `eframe::CreationContext` to determine the actual active renderer,
/// backend, and driver strings (`GL_VENDOR`, `GL_RENDERER`, `GL_VERSION` for
/// `glow`, or `wgpu::AdapterInfo` for `wgpu`).
pub fn describe_active_renderer(cc: &eframe::CreationContext<'_>) -> RendererDiagnostics {
    let os_prefix = os_name();

    if let Some(render_state) = &cc.wgpu_render_state {
        let info = render_state.adapter.get_info();
        let is_software = matches!(info.device_type, eframe::wgpu::DeviceType::Cpu)
            || looks_like_software_renderer(&info.name);
        let backend_label = format!("{:?}", info.backend);
        let status_label = if is_software {
            format!("{os_prefix} · {backend_label} ({} · Software)", info.name)
        } else {
            format!("{os_prefix} · {backend_label} ({})", info.name)
        };
        let detail_line = format!(
            "active renderer: wgpu | backend={:?} | device_type={:?} | adapter=\"{}\" | driver=\"{}\" ({})",
            info.backend, info.device_type, info.name, info.driver, info.driver_info
        );
        return RendererDiagnostics {
            status_label,
            detail_line,
            is_software,
        };
    }

    if let Some(gl) = &cc.gl {
        use eframe::glow::HasContext;
        let (vendor, renderer, version) = unsafe {
            (
                gl.get_parameter_string(eframe::glow::VENDOR),
                gl.get_parameter_string(eframe::glow::RENDERER),
                gl.get_parameter_string(eframe::glow::VERSION),
            )
        };
        let is_software = looks_like_software_renderer(&renderer)
            || looks_like_software_renderer(&vendor)
            || std::env::var("GALLIUM_DRIVER")
                .map(|v| v.eq_ignore_ascii_case("llvmpipe") || v.eq_ignore_ascii_case("softpipe"))
                .unwrap_or(false);
        let short_renderer = summarize_gl_renderer(&renderer);
        let status_label = if is_software {
            format!("{os_prefix} · OpenGL ({short_renderer} · Software)")
        } else {
            format!("{os_prefix} · OpenGL ({short_renderer})")
        };
        let detail_line = format!(
            "active renderer: glow | GL_VENDOR=\"{vendor}\" | GL_RENDERER=\"{renderer}\" | GL_VERSION=\"{version}\" | software={is_software}"
        );
        return RendererDiagnostics {
            status_label,
            detail_line,
            is_software,
        };
    }

    RendererDiagnostics {
        status_label: os_label().to_string(),
        detail_line: format!("active renderer: unknown ({})", os_label()),
        is_software: false,
    }
}

fn looks_like_software_renderer(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("llvmpipe")
        || lower.contains("softpipe")
        || lower.contains("lavapipe")
        || lower.contains("swiftshader")
        || lower.contains("basic render driver")
        || lower.contains("warp")
        || lower.contains("gdi generic")
}

fn summarize_gl_renderer(renderer: &str) -> String {
    let trimmed = renderer.trim();
    if trimmed.is_empty() {
        return "OpenGL".to_string();
    }
    if trimmed.to_ascii_lowercase().starts_with("llvmpipe") {
        return "llvmpipe".to_string();
    }
    if trimmed.to_ascii_lowercase().starts_with("softpipe") {
        return "softpipe".to_string();
    }
    if trimmed.len() > 32 {
        format!("{}...", &trimmed[..29])
    } else {
        trimmed.to_string()
    }
}

fn os_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macOS"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows"
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            "Linux · Wayland"
        } else {
            "Linux · X11"
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        "Desktop"
    }
}

pub fn top_bar_left_inset() -> f32 {
    #[cfg(target_os = "macos")]
    {
        74.0
    }
    #[cfg(not(target_os = "macos"))]
    {
        12.0
    }
}

/// Only macOS uses a borderless full-size content view that needs manual top-bar dragging.
/// Windows and Linux keep native OS window decorations for snapping, tiling, and WM integration.
pub fn supports_custom_titlebar_drag() -> bool {
    cfg!(target_os = "macos")
}

pub fn cmd_key_label() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Cmd"
    }
    #[cfg(not(target_os = "macos"))]
    {
        "Ctrl"
    }
}

pub fn os_label() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macOS · Metal"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows · DX12"
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            "Linux · Wayland / Vulkan"
        } else {
            "Linux · X11 / Vulkan"
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        "Desktop"
    }
}

/// Accent colour matching each OS design language:
/// Windows Fluent blue, macOS system blue, Linux Adwaita blue.
pub fn accent_rgb() -> (u8, u8, u8) {
    #[cfg(target_os = "windows")]
    {
        (0, 103, 192)
    }
    #[cfg(target_os = "macos")]
    {
        (10, 132, 255)
    }
    #[cfg(target_os = "linux")]
    {
        (53, 132, 228)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        (79, 140, 255)
    }
}

/// Corner radius matching each OS: Fluent ~4-8, macOS ~10, Adwaita ~9.
pub fn corner_radius() -> f32 {
    #[cfg(target_os = "windows")]
    {
        6.0
    }
    #[cfg(target_os = "macos")]
    {
        10.0
    }
    #[cfg(target_os = "linux")]
    {
        9.0
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        6.0
    }
}

/// Native UI font files to try, in order. First existing file wins;
/// if none exist the built-in font stays (never blocks startup).
pub fn system_font_paths() -> &'static [&'static str] {
    #[cfg(target_os = "windows")]
    {
        &["C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\arial.ttf"]
    }
    #[cfg(target_os = "macos")]
    {
        &[
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "/Library/Fonts/Arial.ttf",
        ]
    }
    #[cfg(target_os = "linux")]
    {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ]
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        &[]
    }
}

/// CPU software-rendering options via `wgpu`: force `wgpu`'s fallback adapter
/// on primary backends (`DX12 | VULKAN`).
///
/// On Windows 10/11/Server 2022+ this selects Microsoft WARP when available;
/// on Linux it selects lavapipe when installed. On Windows Server 2019 RDP
/// without a GPU, WARP is frequently unavailable or rejected, in which case
/// this returns `None` and HostCode uses Mesa `llvmpipe` via `glow`.
pub async fn cpu_native_options() -> Option<NativeOptions> {
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};
    use eframe::wgpu;
    use std::sync::Arc;

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..Default::default()
    });
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: true,
        })
        .await?;
    let info = adapter.get_info();
    eprintln!(
        "HostCode: wgpu CPU fallback adapter: {} ({:?}, {:?})",
        info.name, info.device_type, info.backend
    );
    let (device, queue) = adapter
        .request_device(
            &wgpu::DeviceDescriptor {
                label: Some("hostcode cpu device"),
                required_features: wgpu::Features::default(),
                required_limits: wgpu::Limits {
                    max_texture_dimension_2d: 8192,
                    ..wgpu::Limits::downlevel_defaults()
                },
                memory_hints: wgpu::MemoryHints::default(),
            },
            None,
        )
        .await
        .ok()?;

    let mut options = native_options(eframe::Renderer::Wgpu);
    options.hardware_acceleration = eframe::HardwareAcceleration::Off;
    options.wgpu_options = WgpuConfiguration {
        wgpu_setup: WgpuSetup::Existing {
            instance: Arc::new(instance),
            adapter: Arc::new(adapter),
            device: Arc::new(device),
            queue: Arc::new(queue),
        },
        ..Default::default()
    };
    Some(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_software_renderer_names() {
        assert!(looks_like_software_renderer("llvmpipe (LLVM 19.1.7, 256 bits)"));
        assert!(looks_like_software_renderer("Microsoft Basic Render Driver"));
        assert!(looks_like_software_renderer("GDI Generic"));
        assert!(!looks_like_software_renderer("NVIDIA GeForce RTX 4060"));
        assert!(!looks_like_software_renderer("AMD Radeon RX 7800 XT"));
    }

    #[test]
    fn glow_software_options_do_not_filter_out_mesa_configs() {
        // Regression: HardwareAcceleration::Off maps to WGL
        // NO_ACCELERATION_ARB, which Mesa llvmpipe (FULL_ACCELERATION_ARB)
        // never matches -> eframe panic "failed to find matching
        // configuration for creating glutin config" on Server 2019 RDP.
        let options = glow_software_native_options();
        assert!(matches!(
            options.hardware_acceleration,
            eframe::HardwareAcceleration::Preferred
        ));
        assert_eq!(options.multisampling, 0);
        assert_eq!(options.depth_buffer, 0);
        assert_eq!(options.stencil_buffer, 0);
    }

    #[test]
    fn summarizes_llvmpipe_gl_renderer() {
        assert_eq!(
            summarize_gl_renderer("llvmpipe (LLVM 19.1.7, 256 bits)"),
            "llvmpipe"
        );
        assert_eq!(summarize_gl_renderer("softpipe"), "softpipe");
    }

    #[test]
    fn detects_mesa_dll_pair_only_when_both_present() {
        let base = std::env::temp_dir().join(format!(
            "hostcode_mesa_probe_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        assert!(!has_mesa_dlls_in_dir(&base));
        std::fs::write(base.join("opengl32.dll"), b"stub").unwrap();
        assert!(!has_mesa_dlls_in_dir(&base));
        std::fs::write(base.join("libgallium_wgl.dll"), b"stub").unwrap();
        assert!(has_mesa_dlls_in_dir(&base));

        let _ = std::fs::remove_dir_all(&base);
    }
}
