//! Modal dialogs: delete confirmation, rename, new folder, paste conflicts.

use super::bulk_rename;
use super::compress;
use super::connect;
use super::disconnect;
use super::icons::{self, Glyph};
use super::modal::{button_row, default_focus, modal, name_field};
#[cfg(windows)]
use super::network_folder;
use super::search;
use super::servers_list;
use super::undo_history;
use crate::theme;
use eframe::egui::{self, Button, Context, RichText, Ui};
use fx_app::{
    Explorer, RemoteDeletePrompt, format_size, format_time, stem_chars, t, tn, tr, validate_name,
};
use fx_core::{Conflict, Resolution};
use std::path::{Path, PathBuf};

const LISTED_NAMES: usize = 5;

pub enum Dialog {
    /// `paths` pin what the user was shown, so a reload behind the dialog cannot redirect the delete.
    Delete {
        paths: Vec<PathBuf>,
        permanent: bool,
    },
    Rename {
        path: PathBuf,
        text: String,
        fresh: bool,
    },
    NewFolder {
        text: String,
        fresh: bool,
    },
    /// `path` pins the bookmark the user picked, so a reorder behind the dialog cannot rename another one.
    RenameBookmark {
        index: usize,
        path: PathBuf,
        text: String,
        fresh: bool,
    },
    /// Renames the whole selection with a chain of rules; boxed because the session is large.
    BulkRename(Box<bulk_rename::State>),
    /// How to compress the selection into a new archive.
    Compress(compress::State),
    /// The address and options of a network folder to connect.
    #[cfg(windows)]
    NetworkFolder(network_folder::State),
    /// Connect to a server, or edit a saved one.
    Connect(connect::State),
    /// The saved servers.
    Servers(servers_list::State),
    /// Both undo stacks, to go back or forward several steps at once.
    UndoHistory(undo_history::State),
    /// Disconnecting this server stops transfers or closes the connection of other tabs.
    Disconnect(fx_core::ServerId),
    /// Searching from a filesystem root; the explorer holds the query that waits for the answer.
    SearchRoot,
    /// A paste found an existing item; only that item waits, the rest of the transfer goes on.
    Conflict {
        transfer: u64,
        conflict: Box<Conflict>,
        apply_to_all: bool,
    },
}

impl Dialog {
    pub fn delete_paths(paths: Vec<PathBuf>, permanent: bool) -> Option<Self> {
        (!paths.is_empty()).then_some(Self::Delete { paths, permanent })
    }

    pub fn rename(explorer: &Explorer) -> Option<Self> {
        let row = explorer.active().selected()?;
        Some(Self::rename_path(explorer.entry_path(row)?))
    }

    /// The bulk dialog for two or more selected items, the single-name dialog for one.
    pub fn rename_selection(ctx: &Context, explorer: &Explorer) -> Option<Self> {
        if explorer.active().selection_len() < 2 {
            return Self::rename(explorer);
        }
        bulk_rename::State::open(ctx, explorer).map(|state| Self::BulkRename(Box::new(state)))
    }

    pub fn rename_path(path: PathBuf) -> Self {
        Self::Rename {
            text: file_name(&path),
            path,
            fresh: true,
        }
    }

    pub fn rename_bookmark(explorer: &Explorer, index: usize) -> Option<Self> {
        let bookmark = explorer.bookmarks().get(index)?;
        Some(Self::RenameBookmark {
            index,
            path: bookmark.path.as_local()?.to_path_buf(),
            text: bookmark.label.clone(),
            fresh: true,
        })
    }

    pub fn new_folder(explorer: &Explorer) -> Self {
        Self::NewFolder {
            text: explorer.suggest_folder_name(),
            fresh: true,
        }
    }

    pub fn compress(explorer: &Explorer) -> Option<Self> {
        compress::State::new(explorer).map(Self::Compress)
    }

    pub fn compress_path(path: &Path) -> Option<Self> {
        compress::State::for_path(path).map(Self::Compress)
    }

    #[cfg(windows)]
    pub fn network_folder() -> Self {
        Self::NetworkFolder(network_folder::State::new())
    }

    pub fn connect() -> Self {
        Self::Connect(connect::State::new())
    }

    pub fn servers() -> Self {
        Self::Servers(servers_list::State::new())
    }

    pub fn undo_history() -> Self {
        Self::UndoHistory(undo_history::State::new())
    }

    pub fn disconnect(id: fx_core::ServerId) -> Self {
        Self::Disconnect(id)
    }

    pub fn edit_server(explorer: &Explorer, id: &fx_app::ServerId) -> Option<Self> {
        explorer
            .server(id)
            .map(|profile| Self::Connect(connect::State::edit(profile)))
    }

    /// The oldest unanswered conflict of any transfer.
    pub fn conflict(explorer: &Explorer) -> Option<Self> {
        explorer.transfers().into_iter().find_map(|t| {
            t.conflict.map(|c| Self::Conflict {
                transfer: t.id,
                conflict: Box::new(c),
                apply_to_all: false,
            })
        })
    }
}

/// Draws the dialog. Returns true when it should be closed.
pub fn show(ctx: &Context, dialog: &mut Dialog, explorer: &mut Explorer) -> bool {
    match dialog {
        Dialog::Delete { paths, permanent } => delete(ctx, explorer, paths, *permanent),
        Dialog::Rename { path, text, fresh } => rename(ctx, explorer, path, text, fresh),
        Dialog::NewFolder { text, fresh } => new_folder(ctx, explorer, text, fresh),
        Dialog::RenameBookmark {
            index,
            path,
            text,
            fresh,
        } => rename_bookmark(ctx, explorer, *index, path, text, fresh),
        Dialog::BulkRename(state) => bulk_rename::show(ctx, state, explorer),
        Dialog::Compress(state) => compress::show(ctx, explorer, state),
        #[cfg(windows)]
        Dialog::NetworkFolder(state) => network_folder::show(ctx, explorer, state),
        Dialog::Connect(state) => {
            let outcome = connect::show(ctx, explorer, state);
            follow_connect(dialog, outcome)
        }
        Dialog::Servers(state) => {
            let outcome = servers_list::show(ctx, explorer, state);
            follow_connect(dialog, outcome)
        }
        Dialog::UndoHistory(state) => undo_history::show(ctx, explorer, state),
        Dialog::Disconnect(id) => disconnect::show(ctx, explorer, id),
        Dialog::SearchRoot => search::root_notice(ctx, explorer),
        Dialog::Conflict {
            transfer,
            conflict,
            apply_to_all,
        } => conflict_dialog(ctx, explorer, *transfer, conflict, apply_to_all),
    }
}

/// Whether the dialog is done. An SMB share carries on in the network folder dialog (Windows).
fn follow_connect(dialog: &mut Dialog, outcome: connect::Outcome) -> bool {
    match outcome {
        connect::Outcome::Open => false,
        connect::Outcome::Close => true,
        connect::Outcome::NetworkFolder(address) => {
            show_network_folder(dialog, address);
            cfg!(not(windows))
        }
    }
}

#[cfg(windows)]
fn show_network_folder(dialog: &mut Dialog, address: Option<String>) {
    *dialog = Dialog::NetworkFolder(network_folder::State::with_address(address));
}

#[cfg(not(windows))]
fn show_network_folder(_dialog: &mut Dialog, _address: Option<String>) {}

fn conflict_dialog(
    ctx: &Context,
    explorer: &mut Explorer,
    transfer: u64,
    c: &Conflict,
    apply_to_all: &mut bool,
) -> bool {
    if !conflict_pending(explorer, transfer, c) {
        return true;
    }
    modal(ctx, "conflict-dialog", |ui| {
        conflict_header(ui, c);
        conflict_table(ui, c);
        ui.add_space(6.0);
        ui.checkbox(apply_to_all, t("conflict.apply_all"));
        let mut answer = ConflictAnswer::Pending;
        let can_replace = explorer.can_replace_at(&c.dst);
        button_row(ui, |ui| answer = conflict_buttons(ui, c, can_replace));
        apply_answer(explorer, transfer, c.id, *apply_to_all, answer)
    })
}

enum ConflictAnswer {
    Pending,
    Resolve(Resolution),
    CancelTransfer,
}

/// False once the conflict was answered elsewhere (apply to all) or the transfer ended.
fn conflict_pending(explorer: &Explorer, transfer: u64, c: &Conflict) -> bool {
    explorer
        .transfers()
        .iter()
        .any(|t| t.id == transfer && t.conflict.as_ref().is_some_and(|p| p.id == c.id))
}

fn conflict_header(ui: &mut Ui, c: &Conflict) {
    let heading_key = if c.dst_is_dir {
        "conflict.folder_exists"
    } else {
        "conflict.file_exists"
    };
    ui.heading(tr(heading_key, &[("name", &file_name(&c.dst))]));
    if let Some(parent) = c.dst.parent() {
        let dir = parent.display().to_string();
        dim_label(ui, tr("conflict.location", &[("dir", &dir)]));
    }
    ui.add_space(6.0);
}

fn conflict_table(ui: &mut Ui, c: &Conflict) {
    egui::Grid::new("conflict")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            let sides = [
                (
                    "conflict.existing",
                    c.dst_is_dir,
                    c.dst_size,
                    c.dst_modified,
                ),
                ("conflict.new", c.src_is_dir, c.src_size, c.src_modified),
            ];
            for (label, is_dir, size, modified) in sides {
                dim_label(ui, t(label));
                ui.label(describe_side(is_dir, size, modified));
                ui.end_row();
            }
        });
}

fn describe_side(is_dir: bool, size: u64, modified: Option<std::time::SystemTime>) -> String {
    let when = modified.map_or_else(|| "—".to_owned(), format_time);
    if is_dir {
        return tr("conflict.folder_modified", &[("time", &when)]);
    }
    tr(
        "conflict.file_modified",
        &[("size", &format_size(size)), ("time", &when)],
    )
}

fn conflict_buttons(ui: &mut Ui, c: &Conflict, can_replace: bool) -> ConflictAnswer {
    // A file cannot replace a folder (or the reverse): only skip or keep both.
    let replaceable = can_replace && !c.src_is_dir && !c.dst_is_dir;
    let keep = ui.button(t("conflict.keep_both"));
    let replace = ui.add_enabled(replaceable, Button::new(t("conflict.replace")));
    let skip = ui.button(t("conflict.skip"));
    default_focus(ui, &keep);
    let cancel = ui.button(t("conflict.cancel_transfer"));
    if replace.clicked() {
        return ConflictAnswer::Resolve(Resolution::Overwrite);
    }
    if keep.clicked() {
        return ConflictAnswer::Resolve(Resolution::KeepBoth);
    }
    if skip.clicked() {
        return ConflictAnswer::Resolve(Resolution::Skip);
    }
    if cancel.clicked() {
        return ConflictAnswer::CancelTransfer;
    }
    ConflictAnswer::Pending
}

/// Forwards the answer to the transfer. Returns true when the dialog is done.
fn apply_answer(
    explorer: &mut Explorer,
    transfer: u64,
    conflict: u64,
    apply_to_all: bool,
    answer: ConflictAnswer,
) -> bool {
    match answer {
        ConflictAnswer::Pending => false,
        ConflictAnswer::Resolve(resolution) => {
            explorer.answer_conflict(transfer, conflict, resolution, apply_to_all);
            true
        }
        ConflictAnswer::CancelTransfer => {
            explorer.cancel_transfer(transfer);
            true
        }
    }
}

/// What the delete dialog says and how its confirm button looks.
struct DeleteLook {
    title: String,
    /// Shown in an error box; only when the items cannot be recovered.
    warning: Option<String>,
    confirm: &'static str,
    permanent: bool,
}

fn delete_look(
    paths: &[PathBuf],
    permanent: bool,
    remote: Option<RemoteDeletePrompt>,
) -> DeleteLook {
    if let Some(prompt) = remote {
        return DeleteLook {
            title: prompt.title,
            warning: prompt.warning,
            confirm: prompt.confirm,
            permanent: prompt.permanent,
        };
    }
    let confirm = if permanent {
        t("button.delete_permanently")
    } else {
        t("button.move_to_trash")
    };
    DeleteLook {
        title: delete_title(paths, permanent),
        warning: None,
        confirm,
        permanent,
    }
}

fn delete(ctx: &Context, explorer: &mut Explorer, paths: &[PathBuf], permanent: bool) -> bool {
    let look = delete_look(paths, permanent, explorer.remote_delete_prompt(paths));
    modal(ctx, "delete-dialog", |ui| {
        if look.permanent {
            ui.label(RichText::new(&look.title).heading().color(theme::error()));
        } else {
            ui.heading(&look.title);
        }
        if let Some(warning) = &look.warning {
            warning_box(ui, warning);
        }
        list_names(ui, paths);
        let mut close = false;
        button_row(ui, |ui| {
            close = delete_buttons(ui, explorer, paths, &look, permanent)
        });
        close
    })
}

fn warning_box(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, theme::error()))
        .corner_radius(6)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                let (icon, _) =
                    ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                icons::glyph(ui, icon, Glyph::Warning, theme::error());
                ui.add(egui::Label::new(text).wrap());
            });
        });
}

fn delete_title(paths: &[PathBuf], permanent: bool) -> String {
    let (single, multi) = if permanent {
        (
            "dialog.delete.permanent_single",
            "dialog.delete.permanent_multi",
        )
    } else {
        ("dialog.delete.trash_single", "dialog.delete.trash_multi")
    };
    match paths {
        [only] => tr(single, &[("name", &file_name(only))]),
        _ => tn(multi, paths.len() as u64, &[]),
    }
}

fn list_names(ui: &mut Ui, paths: &[PathBuf]) {
    if paths.len() <= 1 {
        return;
    }
    ui.add_space(6.0);
    for path in paths.iter().take(LISTED_NAMES) {
        dim_label(ui, file_name(path));
    }
    if let Some(more) = paths.len().checked_sub(LISTED_NAMES).filter(|&n| n > 0) {
        dim_label(ui, tr("dialog.delete.more", &[("n", &more.to_string())]));
    }
}

/// Returns true when the dialog is done.
fn delete_buttons(
    ui: &mut Ui,
    explorer: &mut Explorer,
    paths: &[PathBuf],
    look: &DeleteLook,
    permanent: bool,
) -> bool {
    let color = if look.permanent {
        theme::error()
    } else {
        theme::accent()
    };
    let confirm = ui.add(Button::new(RichText::new(look.confirm).color(color)));
    let cancel = ui.add(Button::new(t("button.cancel")));
    default_focus(ui, if look.permanent { &cancel } else { &confirm });
    if confirm.clicked() {
        explorer.delete_paths(paths.to_vec(), permanent);
    }
    confirm.clicked() || cancel.clicked()
}

struct NameForm {
    id: &'static str,
    heading: &'static str,
    confirm: &'static str,
    select_stem: bool,
    /// `None` when valid; an empty message disables confirming without showing anything.
    validate: fn(&str) -> Option<String>,
}

#[derive(PartialEq)]
enum NameOutcome {
    Open,
    Cancelled,
    Confirmed,
}

impl NameOutcome {
    fn closes(&self) -> bool {
        *self != Self::Open
    }
}

/// Modal with a name field, a confirm button and cancel. Enter in the field confirms.
fn name_dialog(ctx: &Context, form: &NameForm, text: &mut String, fresh: &mut bool) -> NameOutcome {
    let mut outcome = NameOutcome::Open;
    let closed = modal(ctx, form.id, |ui| {
        let heading = ui.heading(t(form.heading)).id;
        ui.add_space(6.0);
        let select = form.select_stem.then(|| stem_chars(text));
        let submit = name_field(ui, text, fresh, select, heading);
        let error = (form.validate)(text);
        if let Some(message) = error.as_deref().filter(|m| !m.is_empty()) {
            ui.colored_label(theme::error(), message);
        }
        let valid = error.is_none();
        button_row(ui, |ui| {
            let ok = ui.add_enabled(valid, Button::new(t(form.confirm)));
            let cancel = ui.button(t("button.cancel"));
            outcome = if valid && (ok.clicked() || submit) {
                NameOutcome::Confirmed
            } else if cancel.clicked() {
                NameOutcome::Cancelled
            } else {
                NameOutcome::Open
            };
        });
        outcome.closes()
    });
    if closed && outcome == NameOutcome::Open {
        return NameOutcome::Cancelled;
    }
    outcome
}

fn invalid_name(text: &str) -> Option<String> {
    validate_name(text).err().map(|e| e.to_string())
}

fn blank_label(text: &str) -> Option<String> {
    text.trim().is_empty().then(String::new)
}

fn rename(
    ctx: &Context,
    explorer: &mut Explorer,
    path: &Path,
    text: &mut String,
    fresh: &mut bool,
) -> bool {
    let form = NameForm {
        id: "rename-dialog",
        heading: "cmd.rename",
        confirm: "button.rename",
        select_stem: true,
        validate: invalid_name,
    };
    let outcome = name_dialog(ctx, &form, text, fresh);
    let unchanged = *text == file_name(path);
    if outcome == NameOutcome::Confirmed && !unchanged {
        explorer.rename_path(path.to_path_buf(), text);
    }
    outcome.closes()
}

fn rename_bookmark(
    ctx: &Context,
    explorer: &mut Explorer,
    index: usize,
    path: &Path,
    text: &mut String,
    fresh: &mut bool,
) -> bool {
    let form = NameForm {
        id: "rename-bookmark-dialog",
        heading: "cmd.rename_bookmark",
        confirm: "button.rename",
        select_stem: false,
        validate: blank_label,
    };
    let outcome = name_dialog(ctx, &form, text, fresh);
    let same_bookmark = explorer
        .bookmarks()
        .get(index)
        .and_then(|b| b.path.as_local())
        == Some(path);
    if outcome == NameOutcome::Confirmed && same_bookmark {
        explorer.rename_bookmark(index, text);
    }
    outcome.closes()
}

fn new_folder(ctx: &Context, explorer: &mut Explorer, text: &mut String, fresh: &mut bool) -> bool {
    let form = NameForm {
        id: "new-folder-dialog",
        heading: "cmd.new_folder",
        confirm: "button.create",
        select_stem: false,
        validate: invalid_name,
    };
    let outcome = name_dialog(ctx, &form, text, fresh);
    if outcome == NameOutcome::Confirmed {
        explorer.create_folder(text);
    }
    outcome.closes()
}

fn dim_label(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).color(theme::dim()));
}

fn file_name(path: &std::path::Path) -> String {
    fx_app::display_name(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Key;
    use egui_kittest::Harness;

    #[test]
    fn a_dialog_stays_until_it_is_dismissed() {
        let dir = tempfile::tempdir().unwrap();
        let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
        let mut dialog = Dialog::delete_paths(vec![dir.path().join("a")], false).unwrap();
        let mut harness = Harness::new_ui_state(
            |ui, closed: &mut bool| *closed |= show(ui.ctx(), &mut dialog, &mut explorer),
            false,
        );
        harness.run();
        assert!(!harness.state());
        harness.key_press(Key::Escape);
        harness.run();
        assert!(harness.state());
    }
}
