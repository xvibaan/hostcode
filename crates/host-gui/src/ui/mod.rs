pub mod agents_panel;
pub mod desktop_drawer;
pub mod downloads_panel;
pub mod research_panel;
pub mod sidebar;
pub mod status_bar;
pub mod terminal_panel;
pub mod theme;
pub mod top_bar;
pub mod workspace;

use crate::runtime::UiCommand;
use crate::state::AppState;

pub fn render_app(ctx: &egui::Context, state: &mut AppState) -> Vec<UiCommand> {
    let mut commands = Vec::new();

    top_bar::render(ctx, state);
    status_bar::render(ctx, state);

    if state.layout.sidebar_open {
        sidebar::render(ctx, state);
    }

    if state.layout.desktop_drawer_open {
        desktop_drawer::render(ctx, state);
    }

    if state.layout.terminal_open {
        terminal_panel::render(ctx, state, &mut commands);
    }

    workspace::render(ctx, state, &mut commands);
    commands
}
