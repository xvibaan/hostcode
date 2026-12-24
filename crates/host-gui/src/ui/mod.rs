pub mod agents_panel;
pub mod command_palette;
pub mod desktop_drawer;
pub mod downloads_panel;
pub mod overview_panel;
pub mod research_panel;
pub mod sidebar;
pub mod status_bar;
pub mod terminal_panel;
pub mod theme;
pub mod top_bar;
pub mod workspace;

use crate::runtime::UiCommand;
use crate::state::AppState;

pub fn render_app(ui: &mut egui::Ui, state: &mut AppState) -> Vec<UiCommand> {
    let mut commands = Vec::new();

    top_bar::render(ui, state);
    status_bar::render(ui, state);

    if state.layout.sidebar_open {
        sidebar::render(ui, state);
    }

    if state.layout.desktop_drawer_open {
        desktop_drawer::render(ui, state);
    }

    if state.layout.terminal_open {
        terminal_panel::render(ui, state, &mut commands);
    }

    if state.layout.overview_open {
        overview_panel::render(ui, state, &mut commands);
    }

    workspace::render(ui, state, &mut commands);
    command_palette::render(ui, state, &mut commands);
    commands
}
