//! The user's own entries at the end of a context menu.

use super::icons::{self, lucide};
use super::menu;
use crate::action::Action;
use eframe::egui::Ui;
use fx_app::{Explorer, MenuNode, Selection, t};

/// Draws the entries that apply to `selection`; nothing where there are none.
pub(super) fn show(
    ui: &mut Ui,
    explorer: &Explorer,
    selection: Option<Selection>,
    actions: &mut Vec<Action>,
) {
    let Some(selection) = selection else {
        return;
    };
    let nodes = explorer.custom_menu(&selection);
    if nodes.is_empty() {
        return;
    }
    ui.separator();
    menu::heading(ui, t("menu.custom_actions"));
    let mut picked = None;
    lines(ui, &nodes, &mut picked);
    if let Some(index) = picked {
        actions.push(Action::RunMenuEntry { index, selection });
    }
}

fn lines(ui: &mut Ui, nodes: &[MenuNode], picked: &mut Option<usize>) {
    for node in nodes {
        line(ui, node, picked);
    }
}

fn line(ui: &mut Ui, node: &MenuNode, picked: &mut Option<usize>) {
    match node {
        MenuNode::Entry { index, label, icon } => {
            if menu::item(ui, icons::menu_entry(icon), label, "", true) {
                *picked = Some(*index);
            }
        }
        MenuNode::Group { label, entries } => {
            menu::submenu(ui, lucide::GROUP, label, |ui| lines(ui, entries, picked));
        }
    }
}
