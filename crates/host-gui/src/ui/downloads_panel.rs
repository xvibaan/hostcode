//! End-to-end Downloads Hub UI for HostCode GUI.
//!
//! - Shows hardware-sized local model recommendation (`host_ai_api::local_tier`)
//! - Explicit, user-initiated downloads only (zero silent downloads)
//! - Ollama local model pulls with live NDJSON progress & installed model detection
//! - Direct HTTPS file/model/release downloads via `curl` with progress, cancel, and SHA-256 verification
//! - Disk-backed downloaded files list with Open-in-Editor and Delete actions

use egui::{Color32, Frame, Margin, ProgressBar, RichText, CornerRadius, ScrollArea, Stroke, TextEdit};

use crate::downloads::{
    format_bytes, sanitize_filename, validate_download_url, CatalogKind, DownloadSpec,
};
use crate::runtime::UiCommand;
use crate::state::{AppState, DownloadStatus, DownloadTaskState};
use crate::ui::theme;

pub fn render(ui: &mut egui::Ui, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Downloads & Local Models").strong().size(15.0));
        ui.separator();
        ui.label(
            RichText::new("API-first · explicit user downloads only (no silent downloads)")
                .small()
                .color(theme::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Refresh Local Files").clicked() {
                state.refresh_downloaded_files();
            }
            if ui.button("Probe Ollama").clicked() {
                commands.push(UiCommand::RefreshOllamaModels {
                    endpoint: state.ollama_endpoint.clone(),
                });
            }
        });
    });

    if let Some(notice) = &state.downloads_notice {
        ui.add_space(4.0);
        ui.label(RichText::new(notice).small().color(theme::ACCENT_SECONDARY));
    }

    ui.separator();

    ScrollArea::vertical()
        .id_salt("hostcode_downloads_hub_scroll")
        .show(ui, |ui| {
            // 1. Hardware Sizing & Ollama Status
            card(ui, "Hardware Profile & Local Runtime", |ui| {
                let rec = state.hardware_rec.clone();
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Detected RAM: {} GiB · CPU cores: {} · Tier: {:?} · Recommended local spec: {} (ctx {}, {} threads)",
                            rec.ram_gib,
                            rec.cores,
                            rec.tier,
                            rec.model_spec,
                            rec.context_tokens,
                            rec.threads
                        ))
                        .small(),
                    );
                    if ui
                        .small_button(format!("Pull Recommended ({})", rec.recommended_ollama_tag))
                        .clicked()
                    {
                        let tag = rec.recommended_ollama_tag.to_string();
                        queue_download(
                            state,
                            commands,
                            format!("ollama:{}", tag),
                            DownloadSpec::OllamaPull {
                                model_tag: tag,
                                endpoint: state.ollama_endpoint.clone(),
                            },
                        );
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let color = if state.ollama_reachable {
                        Color32::from_rgb(74, 222, 128)
                    } else {
                        theme::TEXT_MUTED
                    };
                    ui.label(
                        RichText::new(format!(
                            "Ollama ({}): {}",
                            state.ollama_endpoint, state.ollama_status_detail
                        ))
                        .small()
                        .color(color),
                    );
                });
                if !state.ollama_models.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "Installed Ollama models: {}",
                            state.ollama_models.join(", ")
                        ))
                        .small()
                        .color(theme::ACCENT_SECONDARY),
                    );
                }
                ui.label(
                    RichText::new(format!(
                        "Download directory: {}",
                        state.download_dir.display()
                    ))
                    .monospace()
                    .small()
                    .color(theme::TEXT_MUTED),
                );
            });

            ui.add_space(8.0);

            // 2. Curated Catalog (Ollama Local Models + Direct Release Archive)
            card(ui, "Catalog (Click to Download)", |ui| {
                let items = state.catalog.clone();
                for item in items {
                    Frame::NONE
                        .fill(theme::BG_PANEL)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(item.name).strong()).on_hover_text(item.id);
                                        ui.label(
                                            RichText::new(format!(
                                                "[{} · {}]",
                                                item.category, item.size_hint
                                            ))
                                            .small()
                                            .color(theme::TEXT_MUTED),
                                        );
                                    });
                                    ui.label(
                                        RichText::new(item.description)
                                            .small()
                                            .color(theme::TEXT_MUTED),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| match &item.kind {
                                        CatalogKind::OllamaModel { tag } => {
                                            if ui.button("Pull via Ollama").clicked() {
                                                queue_download(
                                                    state,
                                                    commands,
                                                    format!("ollama:{}", tag),
                                                    DownloadSpec::OllamaPull {
                                                        model_tag: (*tag).to_string(),
                                                        endpoint: state.ollama_endpoint.clone(),
                                                    },
                                                );
                                            }
                                        }
                                        CatalogKind::DirectHttps { url, filename } => {
                                            if ui.button("Download").clicked() {
                                                queue_download(
                                                    state,
                                                    commands,
                                                    (*filename).to_string(),
                                                    DownloadSpec::DirectFile {
                                                        url: (*url).to_string(),
                                                        filename: (*filename).to_string(),
                                                        dest_dir: state.download_dir.clone(),
                                                        expected_sha256: None,
                                                    },
                                                );
                                            }
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(4.0);
                }
            });

            ui.add_space(8.0);

            // 3. Custom Ollama Pull & Custom HTTPS File Download
            card(ui, "Custom Download (Ollama Model or HTTPS File)", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Ollama tag:");
                    ui.add(
                        TextEdit::singleline(&mut state.custom_ollama_tag)
                            .desired_width(210.0)
                            .hint_text("e.g. qwen2.5-coder:3b"),
                    );
                    if ui.button("Pull Model").clicked() {
                        let tag = state.custom_ollama_tag.trim().to_string();
                        if tag.is_empty() {
                            state.downloads_notice = Some("Enter an Ollama model tag first".into());
                        } else {
                            queue_download(
                                state,
                                commands,
                                format!("ollama:{}", tag),
                                DownloadSpec::OllamaPull {
                                    model_tag: tag,
                                    endpoint: state.ollama_endpoint.clone(),
                                },
                            );
                        }
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("HTTPS URL:");
                    ui.add(
                        TextEdit::singleline(&mut state.custom_download_url)
                            .desired_width(320.0)
                            .hint_text("https://.../file.gguf or archive.tar.gz"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Filename:");
                    ui.add(
                        TextEdit::singleline(&mut state.custom_download_filename)
                            .desired_width(180.0)
                            .hint_text("output-file.bin"),
                    );
                    ui.label("SHA-256 (optional):");
                    ui.add(
                        TextEdit::singleline(&mut state.custom_download_sha256)
                            .desired_width(220.0)
                            .hint_text("64-hex expected hash"),
                    );
                    if ui.button("Start Download").clicked() {
                        let url = state.custom_download_url.trim().to_string();
                        let filename = if state.custom_download_filename.trim().is_empty() {
                            url.rsplit('/').next().unwrap_or("download.bin").to_string()
                        } else {
                            state.custom_download_filename.trim().to_string()
                        };
                        let sha = state.custom_download_sha256.trim().to_string();
                        if let Err(e) = validate_download_url(&url) {
                            state.downloads_notice = Some(e);
                        } else if let Err(e) = sanitize_filename(&filename) {
                            state.downloads_notice = Some(e);
                        } else {
                            queue_download(
                                state,
                                commands,
                                filename.clone(),
                                DownloadSpec::DirectFile {
                                    url,
                                    filename,
                                    dest_dir: state.download_dir.clone(),
                                    expected_sha256: if sha.is_empty() { None } else { Some(sha) },
                                },
                            );
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // 4. Active & Recent Downloads Queue
            card(ui, "Transfer Queue", |ui| {
                if state.download_tasks.is_empty() {
                    ui.label(
                        RichText::new("No downloads started yet.")
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                } else {
                    let mut cancel_ids = Vec::new();
                    for task in state.download_tasks.iter().rev() {
                        Frame::NONE
                            .fill(theme::BG_PANEL)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&task.label).strong());
                                    let (badge, color) = match &task.status {
                                        DownloadStatus::Running => {
                                            ("Downloading", theme::ACCENT_SECONDARY)
                                        }
                                        DownloadStatus::Completed => {
                                            ("Completed", Color32::from_rgb(74, 222, 128))
                                        }
                                        DownloadStatus::Cancelled => ("Cancelled", theme::TEXT_MUTED),
                                        DownloadStatus::Failed(_) => {
                                            ("Failed", Color32::from_rgb(248, 113, 113))
                                        }
                                    };
                                    ui.label(RichText::new(badge).small().color(color));
                                    if task.status == DownloadStatus::Running
                                        && ui.small_button("Cancel").clicked()
                                    {
                                        cancel_ids.push(task.id);
                                    }
                                });

                                if let Some(total) = task.total_bytes.filter(|&t| t > 0) {
                                    let frac = (task.downloaded_bytes as f32 / total as f32)
                                        .clamp(0.0, 1.0);
                                    ui.add(ProgressBar::new(frac).text(format!(
                                        "{} / {} ({:.0}%)",
                                        format_bytes(task.downloaded_bytes),
                                        format_bytes(total),
                                        frac * 100.0
                                    )));
                                } else if task.downloaded_bytes > 0 {
                                    ui.label(
                                        RichText::new(format!(
                                            "Downloaded: {} · {}",
                                            format_bytes(task.downloaded_bytes),
                                            task.status_text
                                        ))
                                        .small()
                                        .color(theme::TEXT_MUTED),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new(&task.status_text)
                                            .small()
                                            .color(theme::TEXT_MUTED),
                                    );
                                }

                                if let Some(sha) = &task.sha256 {
                                    ui.label(
                                        RichText::new(format!("SHA-256: {}", sha))
                                            .monospace()
                                            .small()
                                            .color(theme::TEXT_MUTED),
                                    );
                                }
                                if let DownloadStatus::Failed(err) = &task.status {
                                    ui.label(
                                        RichText::new(err)
                                            .small()
                                            .color(Color32::from_rgb(248, 113, 113)),
                                    );
                                }
                            });
                        ui.add_space(4.0);
                    }
                    for id in cancel_ids {
                        commands.push(UiCommand::CancelDownload { task_id: id });
                    }
                }
            });

            ui.add_space(8.0);

            // 5. Downloaded Files on Disk
            card(ui, "Downloaded Files on Disk", |ui| {
                if state.downloaded_files.is_empty() {
                    ui.label(
                        RichText::new("No files saved in the downloads folder yet.")
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                } else {
                    let mut open_path = None;
                    let mut delete_path = None;
                    for entry in &state.downloaded_files {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&entry.name).monospace().small());
                            ui.label(
                                RichText::new(format_bytes(entry.bytes))
                                    .small()
                                    .color(theme::TEXT_MUTED),
                            );
                            if ui.small_button("Open in Editor").clicked() {
                                open_path = Some(entry.path.clone());
                            }
                            if ui.small_button("Delete").clicked() {
                                delete_path = Some(entry.path.clone());
                            }
                        });
                    }
                    if let Some(p) = open_path {
                        match state.open_file_from_disk(&p) {
                            Ok(_) => {
                                state.layout.workspace_mode = crate::state::WorkspaceMode::Split;
                                state.mark_layout_dirty();
                            }
                            Err(e) => state.downloads_notice = Some(e),
                        }
                    }
                    if let Some(p) = delete_path {
                        match std::fs::remove_file(&p) {
                            Ok(()) => {
                                state.refresh_downloaded_files();
                                state.downloads_notice =
                                    Some(format!("Deleted '{}'", p.display()));
                            }
                            Err(e) => {
                                state.downloads_notice =
                                    Some(format!("Failed deleting '{}': {}", p.display(), e));
                            }
                        }
                    }
                }
            });
        });
}

fn queue_download(
    state: &mut AppState,
    commands: &mut Vec<UiCommand>,
    label: String,
    spec: DownloadSpec,
) {
    let task_id = state.next_download_id;
    state.next_download_id += 1;
    state.download_tasks.push(DownloadTaskState {
        id: task_id,
        label: label.clone(),
        downloaded_bytes: 0,
        total_bytes: None,
        status_text: "Starting...".into(),
        status: DownloadStatus::Running,
        saved_path: None,
        sha256: None,
    });
    state.downloads_notice = Some(format!("Started download: {}", label));
    commands.push(UiCommand::StartDownload { task_id, spec });
}

fn card(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    Frame::NONE
        .fill(theme::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.label(RichText::new(title).strong());
            ui.add_space(4.0);
            body(ui);
        });
}
