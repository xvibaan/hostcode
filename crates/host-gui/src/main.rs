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

/// Renderer order: wgpu GPU first, then wgpu CPU (WARP/llvmpipe software
/// adapter — real GUI window with no GPU, e.g. Windows Server RDP),
/// then glow/OpenGL, then terminal fallback.
/// HOSTCODE_RENDERER=cpu|glow|wgpu forces a single renderer.
#[derive(Clone, Copy, PartialEq)]
enum Attempt {
    Gpu,
    Cpu,
    Glow,
}

fn renderer_attempts() -> Vec<(&'static str, Attempt)> {
    match std::env::var("HOSTCODE_RENDERER")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "glow" | "opengl" => vec![("glow", Attempt::Glow)],
        "wgpu" | "gpu" => vec![("wgpu", Attempt::Gpu)],
        "cpu" | "warp" | "software" => vec![("wgpu-cpu", Attempt::Cpu)],
        _ => vec![
            ("wgpu", Attempt::Gpu),
            ("wgpu-cpu", Attempt::Cpu),
            ("glow", Attempt::Glow),
        ],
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
