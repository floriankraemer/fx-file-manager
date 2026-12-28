//! The menu of a server, shared by its sidebar row and the machine chip of the path bar.

use super::icons::{Icon, lucide};
use super::menu;
use crate::action::Action;
use eframe::egui::Ui;
use fx_app::{Explorer, ServerAction, ServerMenuEntry};
use fx_core::ServerId;

/// There are no side-by-side panes yet, so "Open in other pane" is never offered.
const HAS_PANES: bool = false;

fn icon(action: ServerAction) -> Icon {
    match action {
        ServerAction::OpenInNewTab => lucide::NEW_TAB,
        ServerAction::OpenInOtherPane => lucide::OTHER_PANE,
        ServerAction::OpenStartingFolder => lucide::FOLDER,
        ServerAction::OpenLastFolder => Icon::HISTORY,
        ServerAction::Edit => Icon::PEN,
        ServerAction::Test => lucide::TEST,
        ServerAction::OpenSshTerminal => lucide::TERMINAL,
        ServerAction::Disconnect => lucide::DISCONNECT,
        ServerAction::Remove => Icon::DISCARD,
    }
}

/// Draws the entries; a picked one is raised as an action and the menu closes.
pub fn show(ui: &mut Ui, explorer: &Explorer, id: &ServerId, actions: &mut Vec<Action>) {
    for entry in explorer.server_menu(id, HAS_PANES) {
        match entry {
            ServerMenuEntry::Separator => {
                ui.separator();
            }
            ServerMenuEntry::Item { action, enabled } => {
                let label = action.label(explorer.is_saved_server(id));
                if menu::item(ui, icon(action), label, "", enabled) {
                    actions.push(Action::ServerMenu(id.clone(), action));
                    ui.close();
                }
            }
        }
    }
}
