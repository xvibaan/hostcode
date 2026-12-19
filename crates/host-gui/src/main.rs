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
/// GUI launch failure is diagnosable after the window/console is gone.
/// Best-effort only; never blocks startup.
fn log_startup(message: &str) {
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

/// Renderer order: wgpu GPU first, then wgpu CPU (WARP software adapter),
/// then glow/OpenGL, then (Windows) a relaunch with the bundled Mesa
/// llvmpipe software OpenGL in the `mesa/` folder next to the exe, then
/// terminal fallback. Mesa is only loaded in that relaunched process, so
/// GPU machines never pay the software-rendering cost.
/// HOSTCODE_RENDERER=cpu|glow|wgpu|mesa forces a single renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Attempt {
    Gpu,
    Cpu,
    Glow,
    Mesa,
}

fn renderer_attempts_for(value: &str) -> Vec<(&'static str, Attempt)> {
    match value.to_ascii_lowercase().as_str() {
        "glow" | "opengl" => vec![("glow", Attempt::Glow)],
        "wgpu" | "gpu" => vec![("wgpu", Attempt::Gpu)],
        "cpu" | "warp" | "software" => vec![("wgpu-cpu", Attempt::Cpu)],
        "mesa" | "llvmpipe" => vec![("mesa-llvmpipe", Attempt::Mesa)],
        _ => vec![
            ("wgpu", Attempt::Gpu),
            ("wgpu-cpu", Attempt::Cpu),
            ("glow", Attempt::Glow),
        ],
    }
}

fn renderer_attempts() -> Vec<(&'static str, Attempt)> {
    renderer_attempts_for(&std::env::var("HOSTCODE_RENDERER").unwrap_or_default())
}

/// Folder holding the bundled Mesa llvmpipe DLLs, if this package has them
/// (Windows x64/x86 packages; absent elsewhere).
fn mesa_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join("mesa");
    if dir.join("opengl32.dll").is_file() && dir.join("libgallium_wgl.dll").is_file() {
        Some(dir)
    } else {
        None
    }
}

/// Point the Windows DLL search at the bundled Mesa folder so the glow
/// renderer's opengl32.dll load resolves to Mesa llvmpipe (CPU software
/// OpenGL) instead of the system OpenGL 1.1 stub on RDP/VM sessions.
#[cfg(windows)]
fn use_bundled_mesa(dir: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn SetDllDirectoryW(path: *const u16) -> i32;
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: wide is a NUL-terminated UTF-16 path that outlives the call.
    unsafe { SetDllDirectoryW(wide.as_ptr()) };
    std::env::set_var("GALLIUM_DRIVER", "llvmpipe");
}

#[cfg(not(windows))]
fn use_bundled_mesa(_dir: &std::path::Path) {}

/// Relaunch this exe in Mesa mode. A fresh process is required because the
/// native opengl32.dll may already be loaded in this one.
fn relaunch_with_mesa(startup_files: &[PathBuf]) -> bool {
    if mesa_dir().is_none() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    eprintln!("HostCode: trying bundled Mesa llvmpipe (CPU software OpenGL)");
    std::process::Command::new(exe)
        .args(startup_files)
        .env("HOSTCODE_RENDERER", "mesa")
        .env("GALLIUM_DRIVER", "llvmpipe")
        .spawn()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesa_is_forced_only_when_asked() {
        assert_eq!(
            renderer_attempts_for("mesa"),
            vec![("mesa-llvmpipe", Attempt::Mesa)]
        );
        assert!(!renderer_attempts_for("")
            .iter()
            .any(|(_, a)| *a == Attempt::Mesa));
    }
}

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("hostcode_gui=info")),
        )
        .init();

    let startup_files: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();

    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to initialize Tokio runtime");
    let handle = tokio_rt.handle().clone();

    if std::env::var("HOSTCODE_RENDERER")
        .unwrap_or_default()
        .eq_ignore_ascii_case("terminal")
    {
        drop(tokio_rt);
        return terminal_fallback::run(&startup_files, "forced by HOSTCODE_RENDERER=terminal")
            .map_err(|e| eframe::Error::AppCreation(Box::new(e)));
    }

    let mut last_error = None;
    for (name, attempt) in renderer_attempts() {
        let options = match attempt {
            Attempt::Gpu => platform::native_options(eframe::Renderer::Wgpu),
            Attempt::Glow => platform::native_options(eframe::Renderer::Glow),
            Attempt::Mesa => {
                match mesa_dir() {
                    Some(dir) => use_bundled_mesa(&dir),
                    None => {
                        eprintln!("HostCode: bundled Mesa llvmpipe not in this package");
                        continue;
                    }
                }
                let mut options = platform::native_options(eframe::Renderer::Glow);
                options.hardware_acceleration = eframe::HardwareAcceleration::Off;
                options
            }
            Attempt::Cpu => match tokio_rt.block_on(platform::cpu_native_options()) {
                Some(options) => options,
                None => {
                    eprintln!("HostCode: no CPU fallback adapter on this machine; trying fallback");
                    continue;
                }
            },
        };
        let handle = handle.clone();
        let startup_files = startup_files.clone();
        let result = eframe::run_native(
            "HostCode",
            options,
            Box::new(move |cc| {
                ui::theme::apply(&cc.egui_ctx);
                Ok(Box::new(app::HostCodeApp::new(cc, handle, startup_files)))
            }),
        );
        match result {
            Ok(()) => {
                drop(tokio_rt);
                return Ok(());
            }
            Err(err) => {
                // e.g. wgpu on Windows Server RDP: black window, "Error:",
                // then exit. Log it and try the next renderer instead.
                log_startup(&format!("renderer {name} failed to start: {err}"));
                eprintln!("HostCode: renderer {name} failed ({err}); trying fallback");
                last_error = Some(err);
            }
        }
    }

    // Last GUI chance on Windows: bundled Mesa llvmpipe in a fresh process.
    let forced = std::env::var("HOSTCODE_RENDERER").unwrap_or_default();
    if forced.is_empty() && relaunch_with_mesa(&startup_files) {
        drop(tokio_rt);
        return Ok(());
    }

    drop(tokio_rt);
    // Both GPU renderers failed (e.g. Windows Server RDP: no wgpu adapter,
    // OpenGL below 2.0). Never just exit: open the terminal workbench so
    // HostCode still works on no-GPU machines.
    let reason = last_error
        .map(|e| e.to_string())
        .unwrap_or_else(|| "no renderer available".to_string());
    log_startup(&format!("GUI failed, terminal fallback: {reason}"));
    terminal_fallback::run(&startup_files, &reason)
        .map_err(|e| eframe::Error::AppCreation(Box::new(e)))
}
