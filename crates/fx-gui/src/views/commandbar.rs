//! Windows-11-style command bar: file commands on the left, Sort/View dropdowns.

use super::icons::{Icon, lucide};
use super::menu;
use super::with_shortcut;
use crate::action::Action;
use crate::command::{Command, hint};
use eframe::egui::{Response, Ui};
use egui_theme::widgets::{self, Button, Kind};
use fx_app::{Explorer, SortColumn, SortSpec, ViewMode, t};

pub fn show(ui: &mut Ui, explorer: &Explorer, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        file_commands(ui, explorer, actions);
        widgets::bar_separator(ui);
        view_commands(ui, explorer, actions);
    });
}

fn file_commands(ui: &mut Ui, explorer: &Explorer, actions: &mut Vec<Action>) {
    let selected = explorer.active().selection_len();
    let caps = explorer.active_caps();
    let writable = explorer.active_archive().is_none() && caps.writable;
    let has_selection = writable && selected > 0;
    let can_rename = writable && explorer.can_rename(selected);
    let new_folder = (lucide::FOLDER_PLUS, t("cmd.new_folder"));
    if command(ui, new_folder, writable, Command::NewFolder) {
        actions.push(Action::NewFolder);
    }
    if command(
        ui,
        (Icon::PEN, t("cmd.rename")),
        can_rename,
        Command::Rename,
    ) {
        actions.push(Action::Rename);
    }
    let permanent = !caps.trash;
    let delete_label = if permanent {
        t("button.delete_permanently")
    } else {
        t("cmd.delete")
    };
    if command(
        ui,
        (Icon::DISCARD, delete_label),
        has_selection,
        Command::Delete,
    ) {
        actions.push(Action::Delete { permanent });
    }
}

fn view_commands(ui: &mut Ui, explorer: &Explorer, actions: &mut Vec<Action>) {
    let resp = dropdown(ui, lucide::SORT, t("cmd.sort"), None);
    widgets::menu(&resp, |ui| sort_menu(ui, explorer.active().sort(), actions));
    let mode = explorer.active().view_mode();
    let icon = match mode {
        ViewMode::Details => lucide::LIST,
        ViewMode::Icons => lucide::GRID,
    };
    let resp = dropdown(ui, icon, t("cmd.view"), Some(t("tip.view")));
    widgets::menu(&resp, |ui| view_menu(ui, mode, actions));
}

/// A ghost button with icon and label for one of the file commands.
fn command(ui: &mut Ui, (icon, label): (Icon, &str), enabled: bool, command: Command) -> bool {
    let shortcut = hint(command);
    let button = Button::new(label).icon(icon).kind(Kind::Ghost);
    ui.add_enabled(enabled, with_shortcut(button, &shortcut))
        .clicked()
}

fn dropdown(ui: &mut Ui, icon: Icon, label: &str, tip: Option<&str>) -> Response {
    let mut button = Button::new(label)
        .icon(icon)
        .trailing(Icon::CHEVRON_DOWN)
        .kind(Kind::Ghost);
    if let Some(tip) = tip {
        button = button.hint(tip);
    }
    ui.add(button)
}

/// The Details and Icons choice, also in the View menu.
pub fn view_menu(ui: &mut Ui, mode: ViewMode, actions: &mut Vec<Action>) {
    for (choice, label) in [
        (ViewMode::Details, t("view.details")),
        (ViewMode::Icons, t("view.icons")),
    ] {
        if menu::radio(ui, label, mode == choice) {
            actions.push(Action::SetViewMode(choice));
        }
    }
}

fn sort_menu(ui: &mut Ui, sort: SortSpec, actions: &mut Vec<Action>) {
    let columns = [
        (SortColumn::Name, t("col.name")),
        (SortColumn::Ext, t("col.ext")),
        (SortColumn::Size, t("col.size")),
        (SortColumn::Modified, t("col.modified")),
        (SortColumn::Created, t("col.created")),
    ];
    for (column, label) in columns {
        if menu::radio(ui, label, sort.column == column) {
            actions.push(Action::SetSort(SortSpec { column, ..sort }));
        }
    }
    ui.separator();
    for (ascending, label) in [(true, t("sort.ascending")), (false, t("sort.descending"))] {
        if menu::radio(ui, label, sort.ascending == ascending) {
            actions.push(Action::SetSort(SortSpec { ascending, ..sort }));
        }
    }
}
