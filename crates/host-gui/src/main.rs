mod app;
mod desktop_control;
mod downloads;
mod editor_io;
mod platform;
mod runtime;
mod state;
mod ui;

use std::path::PathBuf;

use tracing_subscriber::EnvFilter;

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
    let native_options = platform::native_options();

    let result = eframe::run_native(
        "HostCode",
        native_options,
        Box::new(move |cc| {
            ui::theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::HostCodeApp::new(cc, handle, startup_files)))
        }),
    );

    // Keep the Tokio runtime alive for the full lifetime of the window.
    drop(tokio_rt);
    result
}
