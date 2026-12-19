pub mod desktop_drawer;
pub mod sidebar;
pub mod status_bar;
pub mod theme;
pub mod top_bar;
pub mod workspace;

use crate::state::{AppState, UiCommand};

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

    workspace::render(ctx, state, &mut commands);
    commands
}
