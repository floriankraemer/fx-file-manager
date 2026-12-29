//! The context menu of a tab.

use super::chip;
use super::intent::Intent;
use super::layout::{self, Item};
use crate::command::{self, Command};
use crate::theme;
use crate::views::icons::Icon;
use crate::views::icons::lucide;
use crate::views::menu;
use eframe::egui::Ui;
use fx_app::{Explorer, t};

const MIN_WIDTH: f32 = 190.0;

pub fn show(ui: &mut Ui, explorer: &Explorer, index: usize, intents: &mut Vec<Intent>) {
    ui.set_min_width(MIN_WIDTH);
    let tab = &explorer.tabs()[index];
    let id = tab.id();
    if menu::item(ui, lucide::GROUP, t("tab_group.add_to_new"), "", true) {
        intents.push(Intent::NewGroup(id));
    }
    move_to_group(ui, explorer, id, tab.group(), intents);
    if tab.group().is_some() && menu::item(ui, lucide::UNGROUP, t("tab_group.remove"), "", true) {
        intents.push(Intent::RemoveFromGroup(id));
    }
    ui.separator();
    let closable = explorer.tabs().len() > 1;
    // Without native multi-window support there is nowhere to move to.
    if !ui.ctx().embed_viewports()
        && menu::item(
            ui,
            Icon::APP_WINDOW,
            t("tab_group.tab_to_window"),
            "",
            closable,
        )
    {
        intents.push(Intent::MoveToNewWindow(id));
    }
    let hint = command::hint(Command::CloseTab);
    if menu::item(ui, Icon::CANCEL, t("command.close_tab"), &hint, closable) {
        intents.push(Intent::Close(index));
    }
}

/// A submenu of the other groups, in strip order; nothing when there is none.
fn move_to_group(
    ui: &mut Ui,
    explorer: &Explorer,
    tab: u64,
    current: Option<u64>,
    intents: &mut Vec<Intent>,
) {
    let others: Vec<_> = layout::items(explorer)
        .into_iter()
        .filter_map(|item| match item {
            Item::Chip(id) if Some(id) != current => explorer.groups().iter().find(|g| g.id == id),
            _ => None,
        })
        .collect();
    if others.is_empty() {
        return;
    }
    menu::submenu(ui, lucide::MOVE_TO_GROUP, t("tab_group.move_to"), |ui| {
        ui.set_min_width(MIN_WIDTH);
        for group in others {
            let dot = theme::group_color(group.color);
            if menu::dot_item(ui, dot, chip::display_name(&group.name), "", false).clicked() {
                intents.push(Intent::AddToGroup {
                    tab,
                    group: group.id,
                });
            }
        }
    });
}
