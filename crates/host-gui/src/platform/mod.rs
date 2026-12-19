use eframe::NativeOptions;
use egui::ViewportBuilder;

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
    { (0, 103, 192) }
    #[cfg(target_os = "macos")]
    { (10, 132, 255) }
    #[cfg(target_os = "linux")]
    { (53, 132, 228) }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    { (79, 140, 255) }
}

/// Corner radius matching each OS: Fluent ~4-8, macOS ~10, Adwaita ~9.
pub fn corner_radius() -> f32 {
    #[cfg(target_os = "windows")]
    { 6.0 }
    #[cfg(target_os = "macos")]
    { 10.0 }
    #[cfg(target_os = "linux")]
    { 9.0 }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    { 6.0 }
}

/// Native UI font files to try, in order. First existing file wins;
/// if none exist the built-in font stays (never blocks startup).
pub fn system_font_paths() -> &'static [&'static str] {
    #[cfg(target_os = "windows")]
    { &["C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\arial.ttf"] }
    #[cfg(target_os = "macos")]
    { &["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/Helvetica.ttc", "/Library/Fonts/Arial.ttf"] }
    #[cfg(target_os = "linux")]
    { &["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/TTF/DejaVuSans.ttf"] }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    { &[] }
}

/// CPU software-rendering options: force wgpu's fallback adapter.
/// On Windows this is Microsoft WARP (Direct3D software rasterizer,
/// ships with Windows itself — no bundle, no extra licence); on Linux
/// it is llvmpipe/lavapipe when present. This opens the real GUI window
/// on no-GPU machines (Windows Server RDP, VMs, old laptops) where the
/// normal wgpu adapter search finds nothing and OpenGL is below 2.0.
/// Returns None when no fallback adapter exists on this machine.
pub async fn cpu_native_options() -> Option<NativeOptions> {
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};
    use eframe::wgpu;
    use std::sync::Arc;

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY | wgpu::Backends::GL,
        ..Default::default()
    });
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            // The whole point: pick the CPU/software adapter (WARP).
            force_fallback_adapter: true,
        })
        .await?;
    let info = adapter.get_info();
    eprintln!(
        "HostCode: CPU renderer adapter: {} ({:?}, {:?})",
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
