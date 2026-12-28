//! Top menu bar: File, Edit, View and Help.

use super::menu::{self, bar_style};
use super::search::SearchAction;
use crate::action::Action;
use crate::command::{Command, hint};
use crate::views::icons::Icon;
use crate::views::icons::lucide;
use eframe::egui::{self, Ui};
use fx_app::{Density, Explorer, t, tr};

pub fn show(ui: &mut Ui, explorer: &Explorer, actions: &mut Vec<Action>) {
    egui::MenuBar::new().style(bar_style).ui(ui, |ui| {
        ui.menu_button(t("menu.file"), |ui| {
            if menu::item(
                ui,
                Icon::APP_WINDOW,
                t("cmd.new_window"),
                &hint(Command::NewWindow),
                true,
            ) {
                actions.push(Action::NewWindow);
                ui.close();
            }
            let searchable = explorer.active_archive().is_none();
            if menu::item(
                ui,
                Icon::SEARCH,
                t("command.search"),
                &hint(Command::Search),
                searchable,
            ) {
                actions.push(Action::Search(SearchAction::Open));
                ui.close();
            }
            if menu::item(
                ui,
                lucide::COMMAND,
                t("command.command_palette"),
                &hint(Command::Palette),
                true,
            ) {
                actions.push(Action::OpenCommandPalette);
                ui.close();
            }
            if menu::item(
                ui,
                lucide::PLUG,
                t("connect.menu_item"),
                &hint(Command::ConnectToServer),
                true,
            ) {
                actions.push(Action::ConnectToServer);
                ui.close();
            }
            if menu::item(
                ui,
                Icon::SETTINGS,
                t("cmd.settings"),
                &hint(Command::OpenSettings),
                true,
            ) {
                actions.push(Action::OpenSettings);
                ui.close();
            }
            ui.separator();
            if menu::item(ui, lucide::EXIT, t("cmd.exit"), &hint(Command::Exit), true) {
                actions.push(Action::Exit);
                ui.close();
            }
        });
        ui.menu_button(t("menu.edit"), |ui| edit_menu(ui, explorer, actions));
        ui.menu_button(t("menu.view"), |ui| view_menu(ui, explorer, actions));
        ui.menu_button(t("menu.help"), |ui| {
            if menu::item(ui, Icon::INFO, t("menu.about"), &hint(Command::About), true) {
                actions.push(Action::OpenAbout);
                ui.close();
            }
        });
    });
}

fn edit_menu(ui: &mut Ui, explorer: &Explorer, actions: &mut Vec<Action>) {
    let undo = explorer.undo_label().map_or_else(
        || t("undo_history.menu_undo_none").to_owned(),
        |label| tr("undo_history.menu_undo", &[("label", &label)]),
    );
    if menu::item(
        ui,
        Icon::UNDO,
        &undo,
        &hint(Command::Undo),
        explorer.can_undo(),
    ) {
        actions.push(Action::Undo);
        ui.close();
    }
    let redo = explorer.redo_label().map_or_else(
        || t("undo_history.menu_redo_none").to_owned(),
        |label| tr("undo_history.menu_redo", &[("label", &label)]),
    );
    if menu::item(
        ui,
        Icon::REDO,
        &redo,
        &hint(Command::Redo),
        explorer.can_redo(),
    ) {
        actions.push(Action::Redo);
        ui.close();
    }
    ui.separator();
    let history = t("undo_history.menu_open");
    if menu::item(
        ui,
        Icon::HISTORY,
        history,
        &hint(Command::UndoHistory),
        true,
    ) {
        actions.push(Action::OpenUndoHistory);
        ui.close();
    }
}

fn view_menu(ui: &mut Ui, explorer: &Explorer, actions: &mut Vec<Action>) {
    let settings = explorer.settings();
    if menu::check(ui, t("settings.show_hidden"), settings.show_hidden) {
        actions.push(Action::SetShowHidden(!settings.show_hidden));
    }
    if menu::check(ui, t("menu.preview"), settings.show_preview) {
        actions.push(Action::TogglePreview);
    }
    ui.separator();
    super::commandbar::view_menu(ui, explorer.active().view_mode(), actions);
    ui.separator();
    for (density, label) in [
        (Density::Compact, t("density.compact")),
        (Density::Comfortable, t("density.comfortable")),
    ] {
        if menu::radio(ui, label, settings.density == density) {
            actions.push(Action::SetDensity(density));
        }
    }
}
