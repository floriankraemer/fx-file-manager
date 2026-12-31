//! What the Details and Icons views share: clicks, drag and drop and context menus on entries.

use super::custom_menu;
use super::dnd;
use super::menu;
use crate::action::Action;
use crate::command::{Command, hint};
use crate::views::icons::Icon;
use crate::views::icons::lucide;
use eframe::egui::scroll_area::ScrollAreaOutput;
use eframe::egui::{self, Modifiers, Sense, Ui};
use fx_app::{Caps, DirView, Explorer, Tab, archive_folder_name, t, tr};
use fx_core::{CloudPin, EntryKind};
use std::path::{Path, PathBuf};

/// What the user did to the entries this frame; applied once rendering is done.
#[derive(Default)]
pub(super) struct EntryInput {
    pub(super) select: Option<usize>,
    pub(super) activate: Option<usize>,
    pub(super) right_clicked: Option<usize>,
    pub(super) drag_started: Option<usize>,
    /// Dragged paths released on a folder entry, with that folder.
    pub(super) drop: Option<(Vec<PathBuf>, PathBuf)>,
}

/// Read-only state every entry needs, snapshotted before the view borrows the UI.
pub(super) struct EntryContext<'a> {
    pub(super) explorer: &'a Explorer,
    pub(super) view: &'a DirView,
    pub(super) tab: &'a Tab,
    pub(super) folder: &'a Path,
    pub(super) single_click: bool,
    pub(super) can_paste: bool,
}

fn entry_at(ctx: &EntryContext, name: &str) -> PathBuf {
    fx_app::entry_path(ctx.folder, std::ffi::OsStr::new(name))
}

/// Wires one entry's response: context menu, drop onto folders, clicks.
pub(super) fn respond(
    resp: &egui::Response,
    row: usize,
    name: &str,
    kind: EntryKind,
    ctx: &EntryContext,
    out: &mut EntryInput,
    actions: &mut Vec<Action>,
) {
    let is_selected = ctx.tab.is_selected(row);
    if resp.secondary_clicked() && !is_selected {
        out.right_clicked = Some(row);
    }
    let is_dir = kind == EntryKind::Dir;
    resp.context_menu(|ui| {
        let rows = if is_selected {
            ctx.tab.selection()
        } else {
            vec![row]
        };
        let caps = ctx.explorer.active_caps();
        let read_only = ctx.explorer.active_archive().is_some() || !caps.writable;
        let is_archive = ctx.explorer.is_archive_row(row);
        let extract_folder = match ctx.explorer.active_archive() {
            Some(archive) => Some(folder_label(archive)),
            None => is_archive.then(|| folder_label(Path::new(name))),
        };
        let selected = if is_selected {
            ctx.tab.selection_len()
        } else {
            1
        };
        let menu = RowMenu {
            row,
            is_dir,
            is_archive,
            extract_folder,
            zip_name: (!read_only).then(|| ctx.explorer.quick_zip_name(&rows)),
            bookmarked: is_dir && ctx.explorer.is_bookmarked(&entry_at(ctx, name)),
            can_paste: ctx.can_paste,
            read_only,
            can_rename: ctx.explorer.can_rename(selected),
            caps,
            cloud: cfg!(windows) && ctx.explorer.rows_have_cloud(&rows),
        };
        row_menu(ui, &menu, actions);
        let selection = ctx.explorer.menu_selection_of(rows);
        custom_menu::show(ui, ctx.explorer, selection, actions);
    });
    if is_dir
        && dnd::recording(&resp.ctx)
        && let Some(drop) = drop_on_folder(resp, entry_at(ctx, name))
    {
        out.drop = Some(drop);
    }
    record_clicks(resp, row, is_dir && ctx.single_click, out);
}

fn record_clicks(resp: &egui::Response, row: usize, single_click: bool, out: &mut EntryInput) {
    if resp.clicked() {
        out.select = Some(row);
    }
    if resp.drag_started() {
        out.drag_started = Some(row);
    }
    let activated = if single_click {
        resp.clicked()
    } else {
        resp.double_clicked()
    };
    if activated {
        out.activate = Some(row);
    }
}

/// Highlights a folder while entries hover it; returns them with the folder once released there.
fn drop_on_folder(resp: &egui::Response, folder: PathBuf) -> Option<(Vec<PathBuf>, PathBuf)> {
    let dragged = dnd::target(resp, &folder)?;
    Some((dragged.paths.clone(), folder))
}

/// The space `empty` not covered by entries gets the background menu.
pub(super) fn background(
    ui: &mut Ui,
    empty: egui::Rect,
    menu: BackgroundMenu,
    actions: &mut Vec<Action>,
) {
    if empty.height() <= 1.0 {
        return;
    }
    let background = ui.interact(
        empty,
        ui.scope_id().with("entries-background"),
        Sense::click(),
    );
    background.context_menu(|ui| {
        background_menu(ui, &menu, actions);
        let selection = menu.explorer.menu_selection_background();
        custom_menu::show(ui, menu.explorer, selection, actions);
    });
}

/// What the background context menu offers.
pub(super) struct BackgroundMenu<'a> {
    pub(super) explorer: &'a Explorer,
    pub(super) show_hidden: bool,
    pub(super) can_paste: bool,
    /// The archive being browsed.
    pub(super) archive: Option<PathBuf>,
}

/// The part of the scroll area below the last entry.
pub(super) fn below_content<R>(scroll: &ScrollAreaOutput<R>) -> egui::Rect {
    let bottom =
        scroll.inner_rect.top() + scroll.content_size.y - scroll.state.unclamped_offset().y;
    egui::Rect::from_min_max(
        egui::pos2(
            scroll.inner_rect.left(),
            bottom.max(scroll.inner_rect.top()),
        ),
        scroll.inner_rect.max,
    )
}

/// Applies the frame's input in a fixed order: selection first, then activation and drag and drop.
pub(super) fn apply(ui: &Ui, explorer: &mut Explorer, out: EntryInput, modifiers: Modifiers) {
    let tab = explorer.active_mut();
    if let Some(i) = out.right_clicked {
        tab.click(i, false, false);
    }
    if let Some(i) = out.select {
        tab.click(i, modifiers.command, modifiers.shift);
    }
    if let Some(i) = out.activate {
        explorer.activate(i);
    }
    if let Some(i) = out.drag_started {
        start_drag(ui, explorer, i);
    }
    if let Some((paths, folder)) = out.drop {
        let copy = dnd::copying(ui.ctx(), explorer.settings().drag_copy_modifier);
        explorer.drop_into(paths, &folder, copy);
    }
}

fn start_drag(ui: &Ui, explorer: &mut Explorer, row: usize) {
    // Dragging an unselected entry drags just that entry, as in other file managers.
    if !explorer.active().is_selected(row) {
        explorer.active_mut().click(row, false, false);
    }
    let rows = explorer.active().selection();
    let paths = rows
        .iter()
        .filter_map(|&r| explorer.entry_path(r))
        .collect();
    let dragged = dnd::Dragged {
        paths,
        from: explorer.window(),
        in_archive: explorer.active_archive().is_some(),
    };
    dnd::start(ui.ctx(), dragged);
}

/// What the entry context menu offers.
struct RowMenu {
    row: usize,
    is_dir: bool,
    bookmarked: bool,
    can_paste: bool,
    can_rename: bool,
    /// Inside an archive, where nothing can be changed.
    read_only: bool,
    caps: Caps,
    /// The clicked entry is a file that opens as an archive.
    is_archive: bool,
    /// The folder "Extract to" would create; `None` when there is nothing to extract.
    extract_folder: Option<String>,
    zip_name: Option<String>,
    /// Windows only: the selection holds a cloud placeholder.
    cloud: bool,
}

fn folder_label(archive: &Path) -> String {
    archive_folder_name(archive).to_string_lossy().into_owned()
}

fn row_menu(ui: &mut Ui, menu: &RowMenu, actions: &mut Vec<Action>) {
    open_items(ui, menu, actions);
    ui.separator();
    archive_items(ui, menu, actions);
    clipboard_items(ui, menu, actions);
    ui.separator();
    if !menu.read_only {
        change_items(ui, menu, actions);
        ui.separator();
    }
    if menu::item(ui, Icon::COPY_PATH, t("cmd.copy_path"), "", true) {
        actions.push(Action::CopyPath);
    }
    if menu.cloud {
        cloud_items(ui, actions);
    }
    if !menu.read_only && menu.caps.open_with {
        properties_item(ui, actions);
    }
}

fn cloud_items(ui: &mut Ui, actions: &mut Vec<Action>) {
    menu::submenu(ui, lucide::CLOUD, t("cloud.menu"), |ui| {
        if menu::item(ui, lucide::CLOUD_KEEP, t("cloud.keep"), "", true) {
            actions.push(Action::CloudPin(CloudPin::Keep));
        }
        if menu::item(ui, lucide::CLOUD, t("cloud.free_up"), "", true) {
            actions.push(Action::CloudPin(CloudPin::FreeUp));
        }
    });
}

fn change_items(ui: &mut Ui, menu: &RowMenu, actions: &mut Vec<Action>) {
    if menu::item(
        ui,
        Icon::PEN,
        t("cmd.rename"),
        &hint(Command::Rename),
        menu.can_rename,
    ) {
        actions.push(Action::Rename);
    }
    let permanent = !menu.caps.trash;
    let label = if permanent {
        t("button.delete_permanently")
    } else {
        t("cmd.delete")
    };
    if menu::item(ui, Icon::DISCARD, label, &hint(Command::Delete), true) {
        actions.push(Action::Delete { permanent });
    }
}

fn properties_item(ui: &mut Ui, actions: &mut Vec<Action>) {
    let properties = hint(Command::Properties);
    if menu::item(ui, Icon::INFO, t("cmd.properties"), &properties, true) {
        actions.push(Action::Properties);
    }
}

fn open_items(ui: &mut Ui, menu: &RowMenu, actions: &mut Vec<Action>) {
    if menu::item(ui, Icon::OPEN_FOLDER, t("cmd.open"), "Enter", true) {
        actions.push(Action::Open(menu.row));
    }
    let enterable = menu.is_dir || (menu.is_archive && !menu.read_only);
    if enterable && menu::item(ui, lucide::NEW_TAB, t("cmd.open_new_tab"), "", true) {
        actions.push(Action::OpenInNewTab(menu.row));
    }
    let can_open_with = !menu.is_dir && !menu.read_only && menu.caps.open_with;
    if can_open_with && menu::item(ui, Icon::OPEN_WITH, t("cmd.open_with"), "", true) {
        actions.push(Action::OpenWith(menu.row));
    }
    if menu.is_archive && menu::item(ui, Icon::APP_WINDOW, t("cmd.open_system"), "", true) {
        actions.push(Action::OpenInSystem(menu.row));
    }
}

fn archive_items(ui: &mut Ui, menu: &RowMenu, actions: &mut Vec<Action>) {
    if let Some(folder) = &menu.extract_folder {
        extract_items(ui, folder, false, actions);
    }
    if let Some(name) = &menu.zip_name {
        compress_items(ui, name, actions);
    }
    if menu.extract_folder.is_some() || menu.zip_name.is_some() {
        ui.separator();
    }
}

fn extract_items(ui: &mut Ui, folder: &str, whole: bool, actions: &mut Vec<Action>) {
    if menu::item(
        ui,
        lucide::EXTRACT,
        t("cmd.extract_here"),
        &hint(Command::ExtractHere),
        true,
    ) {
        actions.push(Action::Extract {
            to_folder: false,
            whole,
        });
    }
    let label = tr("cmd.extract_to", &[("name", folder)]);
    if menu::item(
        ui,
        lucide::EXTRACT,
        &label,
        &hint(Command::ExtractToFolder),
        true,
    ) {
        actions.push(Action::Extract {
            to_folder: true,
            whole,
        });
    }
}

fn compress_items(ui: &mut Ui, zip_name: &str, actions: &mut Vec<Action>) {
    let label = tr("cmd.compress_zip", &[("name", zip_name)]);
    if menu::item(
        ui,
        lucide::ARCHIVE,
        &label,
        &hint(Command::CompressZip),
        true,
    ) {
        actions.push(Action::CompressZip);
    }
    if menu::item(
        ui,
        lucide::ARCHIVE,
        t("cmd.compress"),
        &hint(Command::Compress),
        true,
    ) {
        actions.push(Action::Compress);
    }
}

fn clipboard_items(ui: &mut Ui, menu: &RowMenu, actions: &mut Vec<Action>) {
    if !menu.read_only && menu::item(ui, lucide::CUT, t("cmd.cut"), &hint(Command::Cut), true) {
        actions.push(Action::Cut);
    }
    if menu::item(ui, Icon::COPY, t("cmd.copy"), &hint(Command::Copy), true) {
        actions.push(Action::Copy);
    }
    if !menu.is_dir {
        return;
    }
    if !menu.read_only && menu::item(ui, lucide::PASTE, t("cmd.paste_into"), "", menu.can_paste) {
        actions.push(Action::PasteInto(menu.row));
    }
    let bookmark = if menu.bookmarked {
        "cmd.remove_bookmark"
    } else {
        "cmd.add_bookmark"
    };
    if menu.caps.open_with && menu::item(ui, bookmark_icon(menu.bookmarked), t(bookmark), "", true)
    {
        actions.push(Action::ToggleBookmark(menu.row));
    }
}

fn bookmark_icon(bookmarked: bool) -> Icon {
    if bookmarked {
        lucide::BOOKMARK_REMOVE
    } else {
        lucide::BOOKMARK_ADD
    }
}

fn background_menu(ui: &mut Ui, menu: &BackgroundMenu, actions: &mut Vec<Action>) {
    match &menu.archive {
        Some(archive) => extract_items(ui, &folder_label(archive), true, actions),
        None => create_items(ui, menu.can_paste, actions),
    }
    if menu::item(
        ui,
        Icon::REFRESH,
        t("cmd.refresh"),
        &hint(Command::Refresh),
        true,
    ) {
        actions.push(Action::Refresh);
    }
    if menu::item(
        ui,
        lucide::SELECT_ALL,
        t("cmd.select_all"),
        &hint(Command::SelectAll),
        true,
    ) {
        actions.push(Action::SelectAll);
    }
    connect_item(ui, actions);
    ui.separator();
    if menu::check(ui, t("settings.show_hidden"), menu.show_hidden) {
        actions.push(Action::SetShowHidden(!menu.show_hidden));
    }
    ui.separator();
    if menu::item(
        ui,
        Icon::SETTINGS,
        t("cmd.settings"),
        &hint(Command::OpenSettings),
        true,
    ) {
        actions.push(Action::OpenSettings);
    }
}

#[cfg(windows)]
fn connect_item(ui: &mut Ui, actions: &mut Vec<Action>) {
    if menu::item(
        ui,
        lucide::NETWORK,
        t("cmd.connect_network_folder"),
        "",
        true,
    ) {
        actions.push(Action::ConnectNetworkFolder);
    }
}

#[cfg(not(windows))]
fn connect_item(_ui: &mut Ui, _actions: &mut Vec<Action>) {}

fn create_items(ui: &mut Ui, can_paste: bool, actions: &mut Vec<Action>) {
    if menu::item(
        ui,
        lucide::FOLDER_PLUS,
        t("cmd.new_folder"),
        &hint(Command::NewFolder),
        true,
    ) {
        actions.push(Action::NewFolder);
    }
    if menu::item(
        ui,
        lucide::PASTE,
        t("cmd.paste"),
        &hint(Command::Paste),
        can_paste,
    ) {
        actions.push(Action::Paste);
    }
}

#[cfg(test)]
mod properties_tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn the_menu_entry_asks_for_the_properties_when_clicked() {
        let mut harness = Harness::new_ui_state(
            |ui, actions: &mut Vec<Action>| properties_item(ui, actions),
            Vec::new(),
        );
        harness.run();
        assert!(harness.state().is_empty());
        harness.get_by_label_contains(t("cmd.properties")).click();
        harness.run();
        assert!(matches!(harness.state()[..], [Action::Properties]));
    }
}
