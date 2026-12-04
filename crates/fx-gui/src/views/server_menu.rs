//! The menu of a server, shared by its sidebar row and the machine chip of the path bar.

use super::menu;
use crate::action::Action;
use eframe::egui::Ui;
use fx_app::{Explorer, ServerMenuEntry};
use fx_core::ServerId;

/// There are no side-by-side panes yet, so "Open in other pane" is never offered.
const HAS_PANES: bool = false;

/// Draws the entries; a picked one is raised as an action and the menu closes.
pub fn show(ui: &mut Ui, explorer: &Explorer, id: &ServerId, actions: &mut Vec<Action>) {
    for entry in explorer.server_menu(id, HAS_PANES) {
        match entry {
            ServerMenuEntry::Separator => {
                ui.separator();
            }
            ServerMenuEntry::Item { action, enabled } => {
                let label = action.label(explorer.is_saved_server(id));
                let picked = if action.destructive() {
                    menu::danger_item(ui, label, enabled)
                } else {
                    menu::item(ui, label, "", enabled)
                };
                if picked {
                    actions.push(Action::ServerMenu(id.clone(), action));
                    ui.close();
                }
            }
        }
    }
}
