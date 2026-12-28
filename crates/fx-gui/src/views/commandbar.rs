//! Windows-11-style command bar: file commands on the left, Sort/View dropdowns.

use super::icons::{self, Icon, lucide};
use super::menu;
use crate::command::{Command, tip};
use crate::{action::Action, theme};
use eframe::egui::{Popup, Response, Sense, TextStyle, Ui, vec2};
use fx_app::{Explorer, SortColumn, SortSpec, ViewMode, t};

const HEIGHT: f32 = 28.0;

pub fn show(ui: &mut Ui, explorer: &Explorer, actions: &mut Vec<Action>) {
    let selected = explorer.active().selection_len();
    let caps = explorer.active_caps();
    let writable = explorer.active_archive().is_none() && caps.writable;
    let has_selection = writable && selected > 0;
    let can_rename = writable && explorer.can_rename(selected);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if command(
            ui,
            lucide::FOLDER_PLUS,
            t("cmd.new_folder"),
            writable,
            false,
        )
        .on_hover_text(tip("tip.new_folder", Command::NewFolder))
        .clicked()
        {
            actions.push(Action::NewFolder);
        }
        if command(ui, Icon::PEN, t("cmd.rename"), can_rename, false)
            .on_hover_text(tip("tip.rename", Command::Rename))
            .clicked()
        {
            actions.push(Action::Rename);
        }
        let permanent = !caps.trash;
        let delete_label = if permanent {
            t("button.delete_permanently")
        } else {
            t("cmd.delete")
        };
        if command(ui, Icon::DISCARD, delete_label, has_selection, false)
            .on_hover_text(tip("tip.delete", Command::Delete))
            .clicked()
        {
            actions.push(Action::Delete { permanent });
        }
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);

        let resp = command(ui, lucide::SORT, t("cmd.sort"), true, true);
        Popup::menu(&resp).show(|ui| sort_menu(ui, explorer.active().sort(), actions));
        let mode = explorer.active().view_mode();
        let glyph = match mode {
            ViewMode::Details => lucide::LIST,
            ViewMode::Icons => lucide::GRID,
        };
        let resp = command(ui, glyph, t("cmd.view"), true, true).on_hover_text(t("tip.view"));
        Popup::menu(&resp).show(|ui| view_menu(ui, mode, actions));
    });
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

/// A flat command button: painted icon, label, optional dropdown chevron.
fn command(ui: &mut Ui, glyph: Icon, label: &str, enabled: bool, chevron: bool) -> Response {
    let font = TextStyle::Button.resolve(ui.style());
    let color = if enabled {
        theme::text()
    } else {
        theme::dim().gamma_multiply(0.6)
    };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let text_w = if label.is_empty() {
        0.0
    } else {
        galley.size().x + 6.0
    };
    let width = 8.0 + 16.0 + text_w + if chevron { 14.0 } else { 0.0 } + 8.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, HEIGHT), sense);
    if enabled && (resp.hovered() || resp.is_pointer_button_down_on()) {
        let fill = if resp.is_pointer_button_down_on() {
            theme::border()
        } else {
            theme::panel_hi()
        };
        ui.painter().rect_filled(rect, 4.0, fill);
    }
    let icon = egui::Rect::from_center_size(rect.left_center() + vec2(16.0, 0.0), vec2(16.0, 16.0));
    icons::glyph(ui, icon, glyph, color);
    if !label.is_empty() {
        ui.painter().galley(
            egui::pos2(icon.right() + 6.0, rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
    }
    if chevron {
        let chev =
            egui::Rect::from_center_size(rect.right_center() - vec2(14.0, 0.0), vec2(10.0, 10.0));
        icons::glyph(ui, chev, Icon::CHEVRON_DOWN, color);
    }
    resp
}
