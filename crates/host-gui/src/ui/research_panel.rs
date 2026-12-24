//! Read-only browser/research workspace with linked search citations.

use egui::{Color32, Frame, Key, Margin, RichText, CornerRadius, ScrollArea, Stroke, TextEdit};

use crate::runtime::UiCommand;
use crate::state::{AppState, WorkspaceMode};
use crate::ui::theme;

pub fn render(ui: &mut egui::Ui, state: &mut AppState, commands: &mut Vec<UiCommand>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Browser & Research").strong().size(16.0));
        ui.label(
            RichText::new("Read-only · public HTTPS · sources shown")
                .small()
                .color(theme::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Agent Chat").clicked() {
                state.layout.workspace_mode = WorkspaceMode::AgentOnly;
                state.mark_layout_dirty();
            }
        });
    });

    ui.horizontal(|ui| {
        let query = ui.add(
            TextEdit::singleline(&mut state.research_query)
                .hint_text("Search the public web...")
                .desired_width((ui.available_width() - 88.0).max(180.0)),
        );
        let enter = query.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let search_clicked = ui
            .add_enabled(!state.research_busy, egui::Button::new("Search"))
            .clicked();
        if (enter || search_clicked) && !state.research_busy {
            let query = state.research_query.trim().to_string();
            if !query.is_empty() {
                state.research_busy = true;
                state.research_notice = None;
                commands.push(UiCommand::SearchWeb {
                    query,
                    trusted: state.workspace_trusted,
                });
            }
        }
    });

    ui.horizontal(|ui| {
        let url = ui.add(
            TextEdit::singleline(&mut state.research_url)
                .hint_text("https://example.org/article")
                .desired_width((ui.available_width() - 78.0).max(180.0)),
        );
        let enter = url.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let open_clicked = ui
            .add_enabled(!state.research_busy, egui::Button::new("Open"))
            .clicked();
        if (enter || open_clicked) && !state.research_busy {
            let url = state.research_url.trim().to_string();
            if !url.is_empty() {
                state.research_busy = true;
                state.research_notice = None;
                commands.push(UiCommand::OpenWebPage {
                    url,
                    trusted: state.workspace_trusted,
                });
            }
        }
    });

    if !state.workspace_trusted {
        ui.label(
            RichText::new("Workspace is untrusted. Grant trust in the top bar to allow read-only web requests.")
                .small()
                .color(Color32::from_rgb(250, 204, 21)),
        );
    }
    if state.research_busy {
        ui.label(
            RichText::new("Loading…")
                .small()
                .color(theme::ACCENT_SECONDARY),
        );
    }
    if let Some(notice) = &state.research_notice {
        ui.label(
            RichText::new(notice)
                .small()
                .color(Color32::from_rgb(248, 113, 113)),
        );
    }

    ui.separator();

    let mut selected_url = None;
    let mut agent_source = None;
    ScrollArea::vertical()
        .id_salt("hostcode_research_panel")
        .show(ui, |ui| {
            if let Some(page) = state.research_page.as_ref() {
                let title = page.title.clone();
                let url = page.url.clone();
                let text = page.text.clone();
                Frame::NONE
                    .fill(theme::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.heading(&title);
                        ui.hyperlink_to(&url, &url);
                        ui.separator();
                        ui.label(&text);
                        ui.add_space(8.0);
                        if ui.button("Prepare Agent Summary").clicked() {
                            agent_source = Some((url.clone(), title.clone(), text.clone()));
                        }
                    });
            }

            if !state.research_results.is_empty() {
                ui.heading("Search results");
                for result in &state.research_results {
                    Frame::NONE
                        .fill(theme::BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::same(9))
                        .show(ui, |ui| {
                            if ui.link(&result.title).clicked() {
                                selected_url = Some(result.url.clone());
                            }
                            ui.hyperlink_to(&result.url, &result.url);
                            if !result.snippet.is_empty() {
                                ui.label(RichText::new(&result.snippet).small());
                            }
                        });
                    ui.add_space(5.0);
                }
            }

            if state.research_results.is_empty() && state.research_page.is_none() {
                ui.vertical_centered(|ui| {
                    ui.add_space(30.0);
                    ui.label(
                        RichText::new("Search the web or open a public HTTPS page.")
                            .color(theme::TEXT_MUTED),
                    );
                    ui.label(
                        RichText::new(
                            "Pages are fetched as text only; scripts and redirects are not run.",
                        )
                        .small()
                        .color(theme::TEXT_MUTED),
                    );
                });
            }
        });

    if let Some((url, title, text)) = agent_source {
        state.agent_input = format!(
            "Summarize this web source. Cite the URL and distinguish claims from evidence.\n\nSource: {url}\nTitle: {title}\n\n{text}"
        );
        state.layout.workspace_mode = WorkspaceMode::AgentOnly;
        state.mark_layout_dirty();
    }

    if let Some(url) = selected_url {
        state.research_url = url.clone();
        state.research_busy = true;
        state.research_notice = None;
        commands.push(UiCommand::OpenWebPage {
            url,
            trusted: state.workspace_trusted,
        });
    }
}
