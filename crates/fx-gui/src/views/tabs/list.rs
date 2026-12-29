//! The "List all tabs" menu: the open tabs by group, and the saved groups.

use super::chip;
use super::intent::Intent;
use super::overflow;
use crate::theme;
use crate::views::icons::Icon;
use crate::views::icons::lucide;
use crate::views::menu;
use eframe::egui::{
    Align, Layout, Popup, PopupCloseBehavior, Rect, RectAlign, ScrollArea, Sense, Ui, vec2,
};
use egui_theme::widgets::{Button, MENU_ITEM_HEIGHT};
use fx_app::{Explorer, SavedGroup, TabGroup, t, tn};

const WIDTH: f32 = 270.0;
/// Side of the button that deletes a saved group.
const DELETE: f32 = MENU_ITEM_HEIGHT;
/// Kept free below the menu when it has to scroll.
const MARGIN: f32 = 80.0;

pub fn button(ui: &mut Ui, rect: Rect, explorer: &Explorer, intents: &mut Vec<Intent>) {
    let response = overflow::icon_button(ui, rect, Icon::CHEVRON_DOWN, t("tabs.list_all"));
    let height = ui.ctx().content_rect().height() - MARGIN;
    Popup::menu(&response)
        .align(RectAlign::BOTTOM_END)
        // Deleting a saved group keeps the menu open.
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(WIDTH);
            // A floating bar would cover the delete buttons at the right edge.
            ui.spacing_mut().scroll.floating = false;
            ScrollArea::vertical().max_height(height).show(ui, |ui| {
                open_tabs(ui, explorer, intents);
                saved_groups(ui, explorer.saved_groups(), intents);
            });
        });
}

fn open_tabs(ui: &mut Ui, explorer: &Explorer, intents: &mut Vec<Intent>) {
    menu::heading(ui, t("tabs.open"));
    let mut open = None;
    for (index, tab) in explorer.tabs().iter().enumerate() {
        let group = tab
            .group()
            .and_then(|id| explorer.groups().iter().find(|g| g.id == id));
        if let Some(group) = group.filter(|_| tab.group() != open) {
            menu::heading(ui, chip::display_name(&group.name));
        }
        open = tab.group();
        if tab_entry(ui, explorer, index, group) {
            intents.push(Intent::Activate(index));
            ui.close();
        }
    }
}

/// Returns true when the tab was clicked.
fn tab_entry(ui: &mut Ui, explorer: &Explorer, index: usize, group: Option<&TabGroup>) -> bool {
    let title = explorer.tab_title(&explorer.tabs()[index]);
    let active = index == explorer.active_index();
    let hint = if active { t("tabs.active") } else { "" };
    let response = match group {
        Some(group) => {
            let dot = theme::group_color(group.color);
            menu::dot_item(ui, dot, &title, hint, active)
        }
        None => menu::item_at(ui, lucide::BLANK, &title, hint, true, active),
    };
    response.clicked()
}

fn saved_groups(ui: &mut Ui, saved: &[SavedGroup], intents: &mut Vec<Intent>) {
    if saved.is_empty() {
        return;
    }
    ui.separator();
    menu::heading(ui, t("tabs.saved"));
    for (index, group) in saved.iter().enumerate() {
        // Rows repeat the same button, so each needs an id of its own.
        ui.push_id(index, |ui| saved_row(ui, index, group, intents));
    }
}

fn saved_row(ui: &mut Ui, index: usize, group: &SavedGroup, intents: &mut Vec<Intent>) {
    let size = vec2(ui.available_width(), DELETE);
    let layout = Layout::right_to_left(Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(DELETE, DELETE), Sense::hover());
        let delete = Button::icon_only(Icon::CANCEL, t("tabs.delete_saved")).compact();
        if ui.put(rect, delete).clicked() {
            intents.push(Intent::DeleteSaved(index));
        }
        ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
            let dot = theme::group_color(group.color);
            let name = chip::display_name(&group.name);
            let count = tn("tabs.count", group.tabs.len() as u64, &[]);
            if menu::dot_item(ui, dot, name, &count, false).clicked() {
                intents.push(Intent::Reopen(index));
                ui.close();
            }
        });
    });
}
