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
