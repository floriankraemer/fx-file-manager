//! The path field with its suggestion list, shown in place of the breadcrumbs while the user types.

use super::path_dropdown::{self, Dropdown};
use eframe::egui::text::{CCursor, CharIndex};
use eframe::egui::text_edit::TextEditOutput;
use eframe::egui::text_selection::CCursorRange;
use eframe::egui::{Align2, EventFilter, Id, Key, Modifiers, TextEdit, Ui, vec2};
use egui_theme::theme::CONTROL_HEIGHT;
use fx_app::{Explorer, SuggestionRow};
use std::path::PathBuf;

pub struct PathEdit {
    pub(super) text: String,
    /// Tab and folder it was opened for; showing anything else cancels the edit.
    tab: usize,
    origin: PathBuf,
    fresh: bool,
    /// Whether the user changed the pre-filled text, which switches from recent to matching folders.
    edited: bool,
    list_open: bool,
    highlight: Option<usize>,
    /// Scroll the highlighted row into view; set by the keys, so the mouse wheel is not fought.
    reveal: bool,
}

pub(super) enum Outcome {
    Editing,
    Cancel,
    Go(PathBuf),
    Typed(String),
}

impl PathEdit {
    pub(super) fn new(explorer: &Explorer) -> Self {
        Self {
            text: explorer.active().location().to_string(),
            tab: explorer.active_index(),
            origin: explorer.active().path().to_path_buf(),
            fresh: true,
            edited: false,
            list_open: true,
            highlight: None,
            reveal: false,
        }
    }

    pub(super) fn is_stale(&self, explorer: &Explorer) -> bool {
        self.tab != explorer.active_index() || self.origin != explorer.active().path()
    }

    fn typed(&self) -> Option<&str> {
        self.edited.then_some(self.text.as_str())
    }

    fn text_changed(&mut self) {
        self.edited = true;
        self.list_open = true;
        self.highlight = None;
    }

    /// Moves the highlight through `len` rows, wrapping; reopens a closed list.
    fn step(&mut self, len: usize, down: bool) {
        self.list_open = true;
        if len == 0 {
            return;
        }
        let next = match (self.highlight, down) {
            (None, true) => 0,
            (None, false) => len - 1,
            (Some(at), true) => (at + 1) % len,
            (Some(at), false) => (at + len - 1) % len,
        };
        self.highlight = Some(next);
        self.reveal = true;
    }

    /// Puts the highlighted, else the first, row into the field.
    fn complete(&mut self, ui: &Ui, id: Id, rows: &[SuggestionRow]) {
        let Some(row) = rows.get(self.highlight.unwrap_or(0)) else {
            return;
        };
        // Joining nothing appends the platform's separator unless the path already ends in one.
        self.text = row.path.join("").display().to_string();
        self.text_changed();
        let end = CCursor::new(CharIndex(self.text.chars().count()));
        let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::one(end)));
        state.store(ui.ctx(), id);
    }
}

/// A focused single-line field filling the breadcrumb area, with suggestions below.
pub(super) fn show(ui: &mut Ui, explorer: &mut Explorer, edit: &mut PathEdit) -> Outcome {
    let id = ui.make_persistent_id("path-edit");
    if edit.fresh {
        ui.memory_mut(|m| m.request_focus(id));
    } else if ui.memory(|m| m.has_focus(id)) {
        let done = keys(ui, id, explorer, edit);
        if !matches!(done, Outcome::Editing) {
            return done;
        }
    }
    let out = field(ui, id, edit);
    let response = &out.response.response;
    if response.changed() {
        edit.text_changed();
    }
    let rect = response.rect;
    let lost_focus = response.lost_focus();
    if std::mem::take(&mut edit.fresh) {
        select_all(ui, id, out, &edit.text);
    }
    let dropdown = suggestions(ui, id, rect, explorer, edit);
    if let Some(path) = dropdown.clicked {
        return Outcome::Go(path);
    }
    if !lost_focus {
        return Outcome::Editing;
    }
    // A press on the list itself must not end the edit before its click arrives.
    if dropdown.pointer_over {
        ui.memory_mut(|m| m.request_focus(id));
        return Outcome::Editing;
    }
    Outcome::Cancel
}

fn field(ui: &mut Ui, id: Id, edit: &mut PathEdit) -> TextEditOutput {
    TextEdit::singleline(&mut edit.text)
        .id(id)
        .align(Align2::LEFT_CENTER)
        .desired_width(ui.available_width())
        .min_size(vec2(0.0, CONTROL_HEIGHT))
        // Escape and, while the list is open, Tab belong to the field rather than to focus handling.
        .event_filter(EventFilter {
            tab: edit.list_open,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
        })
        .show(ui)
}

fn select_all(ui: &Ui, id: Id, out: TextEditOutput, text: &str) {
    let mut state = out.state;
    state
        .cursor
        .set_char_range(Some(CCursorRange::select_all_str(text)));
    state.store(ui.ctx(), id);
}

fn pressed(ui: &Ui, key: Key) -> bool {
    ui.input_mut(|i| i.consume_key(Modifiers::NONE, key))
}

/// Takes the keys the list and the field act on before anything else sees them.
fn keys(ui: &Ui, id: Id, explorer: &mut Explorer, edit: &mut PathEdit) -> Outcome {
    let answer = explorer.path_suggestions(edit.typed());
    let rows = if edit.list_open {
        answer.rows.as_slice()
    } else {
        &[]
    };
    if pressed(ui, Key::Escape) {
        return escape(edit, !rows.is_empty());
    }
    if pressed(ui, Key::Enter) {
        return enter(edit, rows);
    }
    if edit.list_open && pressed(ui, Key::Tab) {
        edit.complete(ui, id, rows);
    }
    for (key, down) in [(Key::ArrowDown, true), (Key::ArrowUp, false)] {
        if pressed(ui, key) {
            edit.step(answer.rows.len(), down);
        }
    }
    Outcome::Editing
}

/// Closes the visible list first, the field otherwise.
fn escape(edit: &mut PathEdit, list_visible: bool) -> Outcome {
    if !list_visible {
        return Outcome::Cancel;
    }
    edit.list_open = false;
    edit.highlight = None;
    Outcome::Editing
}

fn enter(edit: &PathEdit, rows: &[SuggestionRow]) -> Outcome {
    edit.highlight.and_then(|at| rows.get(at)).map_or_else(
        || Outcome::Typed(edit.text.clone()),
        |row| Outcome::Go(row.path.clone()),
    )
}

fn suggestions(
    ui: &Ui,
    id: Id,
    field: eframe::egui::Rect,
    explorer: &mut Explorer,
    edit: &mut PathEdit,
) -> Dropdown {
    if !edit.list_open {
        return Dropdown::default();
    }
    let answer = explorer.path_suggestions(edit.typed());
    let reveal = std::mem::take(&mut edit.reveal);
    let highlight = edit.highlight.map(|at| (at, reveal));
    path_dropdown::show(ui.ctx(), id.with("suggestions"), field, &answer, highlight)
}
