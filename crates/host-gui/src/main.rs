mod app;
mod desktop_control;
mod downloads;
mod editor_io;
mod platform;
mod runtime;
mod state;
mod terminal_fallback;
mod ui;

use std::io::Write;
use std::path::PathBuf;

use tracing_subscriber::EnvFilter;

/// Append a startup line to a log file next to the user's data dir so a
/// GUI launch failure (or active renderer confirmation) is diagnosable
/// after the window/console is gone. Best-effort only; never blocks startup.
pub(crate) fn log_startup(message: &str) {
    let Some(dirs) = directories::ProjectDirs::from("com", "hostcode", "HostCode") else {
        return;
    };
    let dir = dirs.data_local_dir();
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("hostcode-gui.log"))
    {
        let _ = writeln!(file, "{message}");
    }
}

/// Renderer fallback plan:
/// - Always tries a real hardware GPU first (`wgpu` on primary native backends:
///   DX12/Vulkan on Windows, Metal on macOS, Vulkan on Linux) so machines with
///   a GPU keep full hardware acceleration even when Mesa DLLs are present.
/// - When no hardware GPU is available:
///   - If bundled Mesa3D (`opengl32.dll` + `libgallium_wgl.dll`) is next to
///     `hostcode-gui.exe` on Windows, selects `glow` with `GALLIUM_DRIVER=llvmpipe`
///     (OpenGL 4.5 CPU software rendering — reliable on Windows Server 2019 RDP),
///     with `wgpu-cpu` (WARP) as secondary fallback.
///   - Otherwise tries `wgpu-cpu` (WARP/lavapipe), then system `glow` (OpenGL).
/// - Last resort: zero-GPU terminal workbench.
///
/// Environment override (`HOSTCODE_RENDERER`):
/// - `auto` (default): automatic fallback order above
/// - `wgpu` | `gpu`: hardware `wgpu` only
/// - `llvmpipe` | `mesa` | `software`: `glow` with `GALLIUM_DRIVER=llvmpipe`
/// - `cpu` | `warp`: `wgpu` CPU fallback adapter only
/// - `glow` | `opengl`: `glow` OpenGL only
/// - `terminal`: zero-GPU terminal workbench
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attempt {
    Gpu,
    GlowMesa,
    Cpu,
    Glow,
}

fn renderer_attempts_for(override_val: &str, has_bundled_mesa: bool) -> Vec<(&'static str, Attempt)> {
    match override_val.trim().to_ascii_lowercase().as_str() {
        "wgpu" | "gpu" => vec![("wgpu-gpu", Attempt::Gpu)],
        "llvmpipe" | "mesa" | "software" => vec![("glow-llvmpipe", Attempt::GlowMesa)],
        "cpu" | "warp" => vec![("wgpu-cpu", Attempt::Cpu)],
        "glow" | "opengl" => vec![("glow", Attempt::Glow)],
        _ if has_bundled_mesa => vec![
            ("wgpu-gpu", Attempt::Gpu),
            ("glow-llvmpipe", Attempt::GlowMesa),
            ("wgpu-cpu", Attempt::Cpu),
        ],
        _ => vec![
            ("wgpu-gpu", Attempt::Gpu),
            ("wgpu-cpu", Attempt::Cpu),
            ("glow", Attempt::Glow),
        ],
    }
}

fn renderer_attempts() -> Vec<(&'static str, Attempt)> {
    let override_val = std::env::var("HOSTCODE_RENDERER").unwrap_or_default();
    let has_mesa = platform::has_bundled_mesa_opengl();
    if has_mesa {
        log_startup("detected bundled Mesa3D OpenGL DLLs (opengl32.dll + libgallium_wgl.dll)");
    }
    renderer_attempts_for(&override_val, has_mesa)
}

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("hostcode_gui=info")),
        )
        .init();

    let startup_files: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();

    if std::env::var("HOSTCODE_RENDERER")
        .unwrap_or_default()
        .trim()
        .eq_ignore_ascii_case("terminal")
    {
        return terminal_fallback::run(&startup_files, "forced by HOSTCODE_RENDERER=terminal")
            .map_err(|e| eframe::Error::AppCreation(Box::new(e)));
    }

    let attempts = renderer_attempts();
    let explicit_override = !std::env::var("HOSTCODE_RENDERER")
        .unwrap_or_default()
        .trim()
        .is_empty();

    // Configure Mesa env at process start whenever llvmpipe may run —
    // including direct launch (auto mode with bundled DLLs, no wrapper).
    // Mesa reads GALLIUM_DRIVER etc. when its DLL loads; setting them only
    // after the wgpu probe / Tokio threads start is too late on RDP, which
    // made direct exe launch fall through to the terminal fallback while
    // the wrapper script (env set before exec) opened the GUI.
    if attempts
        .iter()
        .any(|(_, a)| matches!(a, Attempt::GlowMesa))
    {
        platform::configure_mesa_llvmpipe_env();
    }

    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to initialize Tokio runtime");
    let handle = tokio_rt.handle().clone();

    let mut last_error = None;
    for (name, attempt) in attempts {
        let options = match attempt {
            Attempt::Gpu => {
                if !explicit_override {
                    match tokio_rt.block_on(platform::probe_hardware_wgpu_adapter()) {
                        Some(info) => {
                            let msg = format!(
                                "hardware GPU detected: {} ({:?}, {:?})",
                                info.name, info.device_type, info.backend
                            );
                            log_startup(&msg);
                            eprintln!("HostCode: {msg}");
                        }
                        None => {
                            let msg =
                                "no hardware wgpu GPU adapter found; skipping wgpu-gpu for software fallback";
                            log_startup(msg);
                            eprintln!("HostCode: {msg}");
                            continue;
                        }
                    }
                }
                platform::gpu_native_options()
            }
            Attempt::GlowMesa => {
                platform::configure_mesa_llvmpipe_env();
                log_startup(
                    "attempting glow-llvmpipe (GALLIUM_DRIVER=llvmpipe, LIBGL_ALWAYS_SOFTWARE=1)",
                );
                eprintln!(
                    "HostCode: starting software OpenGL renderer (Mesa llvmpipe via glow)"
                );
                platform::glow_software_native_options()
            }
            Attempt::Glow => platform::native_options(eframe::Renderer::Glow),
            Attempt::Cpu => match tokio_rt.block_on(platform::cpu_native_options()) {
                Some(options) => options,
                None => {
                    let msg = "no wgpu CPU/WARP fallback adapter available on this machine";
                    log_startup(msg);
                    eprintln!("HostCode: {msg}; trying next fallback");
                    continue;
                }
            },
        };
        let handle = handle.clone();
        let startup_files = startup_files.clone();
        // eframe's glow integration panics (expect) when glutin finds no
        // matching config instead of returning Err; catch it so the next
        // fallback (or terminal workbench) still runs instead of crashing.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            eframe::run_native(
                "HostCode",
                options,
                Box::new(move |cc| {
                    ui::theme::apply(&cc.egui_ctx);
                    Ok(Box::new(app::HostCodeApp::new(cc, handle, startup_files)))
                }),
            )
        }))
        .unwrap_or_else(|panic| {
            let msg = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_string());
            Err(eframe::Error::AppCreation(
                format!("renderer {name} panicked: {msg}").into(),
            ))
        });
        match result {
            Ok(()) => {
                drop(tokio_rt);
                return Ok(());
            }
            Err(err) => {
                log_startup(&format!("renderer {name} failed to start: {err}"));
                eprintln!("HostCode: renderer {name} failed ({err}); trying fallback");
                last_error = Some(err);
            }
        }
    }

    drop(tokio_rt);
    // All GUI renderers failed (e.g. Windows Server 2019 RDP without Mesa DLLs).
    // Never just exit: open the terminal workbench and print an actionable hint.
    let mut reason = last_error
        .map(|e| e.to_string())
        .unwrap_or_else(|| "no renderer available".to_string());
    if cfg!(target_os = "windows") && !platform::has_bundled_mesa_opengl() {
        let dir_hint = platform::executable_dir()
            .map(|d| d.display().to_string())
            .unwrap_or_else(|| "<exe_dir>".to_string());
        reason.push_str(&format!(
            " | Hint: For GUI software rendering on Windows Server 2019 RDP, run packaging/windows/fetch-mesa-llvmpipe.ps1 to place Mesa3D opengl32.dll + libgallium_wgl.dll in {dir_hint}"
        ));
    }
    log_startup(&format!("GUI failed, terminal fallback: {reason}"));
    terminal_fallback::run(&startup_files, &reason)
        .map_err(|e| eframe::Error::AppCreation(Box::new(e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_order_prefers_gpu_then_mesa_when_dlls_present() {
        let plan = renderer_attempts_for("", true);
        assert_eq!(
            plan,
            vec![
                ("wgpu-gpu", Attempt::Gpu),
                ("glow-llvmpipe", Attempt::GlowMesa),
                ("wgpu-cpu", Attempt::Cpu),
            ]
        );
    }

    #[test]
    fn auto_order_without_mesa_uses_gpu_then_warp_then_glow() {
        let plan = renderer_attempts_for("", false);
        assert_eq!(
            plan,
            vec![
                ("wgpu-gpu", Attempt::Gpu),
                ("wgpu-cpu", Attempt::Cpu),
                ("glow", Attempt::Glow),
            ]
        );
    }

    #[test]
    fn explicit_overrides_select_single_renderer() {
        assert_eq!(
            renderer_attempts_for("llvmpipe", false),
            vec![("glow-llvmpipe", Attempt::GlowMesa)]
        );
        assert_eq!(
            renderer_attempts_for("software", false),
            vec![("glow-llvmpipe", Attempt::GlowMesa)]
        );
        assert_eq!(
            renderer_attempts_for("mesa", true),
            vec![("glow-llvmpipe", Attempt::GlowMesa)]
        );
        assert_eq!(
            renderer_attempts_for("wgpu", true),
            vec![("wgpu-gpu", Attempt::Gpu)]
        );
        assert_eq!(
            renderer_attempts_for("warp", true),
            vec![("wgpu-cpu", Attempt::Cpu)]
        );
        assert_eq!(
            renderer_attempts_for("glow", true),
            vec![("glow", Attempt::Glow)]
        );
    }
}
