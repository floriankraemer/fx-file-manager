//! The undo history window: both stacks, newest first, and the buttons to go back or forward to a row.

use super::controls;
use super::modal::{button_row, modal_sized};
use crate::theme;
use eframe::egui::{
    Context, Label, Rect, RichText, Role, ScrollArea, Sense, Stroke, Ui, UiBuilder, WidgetInfo,
    pos2, vec2,
};
use egui_theme::widgets::Button;
use fx_app::{Explorer, HistoryRow, format_time, t, tn, tr};

const WIDTH: f32 = 420.0;
const ROW_HEIGHT: f32 = 26.0;
const LIST_HEIGHT: f32 = 300.0;
const CELL_PAD: f32 = 8.0;
const MARKER_WIDTH: f32 = 3.0;
/// Share of a row taken by the operation; the rest is the time.
const LABEL_SHARE: f32 = 0.72;

/// A row of one of the two lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Redo(usize),
    Undo(usize),
}

pub struct State {
    picked: Option<Pick>,
}

impl State {
    pub fn new() -> Self {
        Self { picked: None }
    }
}

enum Step {
    UndoTo(usize),
    RedoTo(usize),
    Close,
}

/// Draws the window. Returns true when it should be closed.
pub fn show(ctx: &Context, explorer: &mut Explorer, state: &mut State) -> bool {
    let mut step = None;
    let closed = modal_sized(ctx, "undo-history-dialog", WIDTH, |ui| {
        step = content(ui, explorer, state);
        matches!(step, Some(Step::Close))
    });
    match step {
        Some(Step::UndoTo(row)) => explorer.undo_to(row),
        Some(Step::RedoTo(row)) => explorer.redo_to(row),
        _ => return closed,
    }
    state.picked = None;
    closed
}

fn content(ui: &mut Ui, explorer: &Explorer, state: &mut State) -> Option<Step> {
    let history = explorer.undo_history();
    ui.heading(t("undo_history.title"));
    ui.add_space(8.0);
    keep_pick(state, history.redo.len(), history.undo.len());
    if history.redo.is_empty() && history.undo.is_empty() {
        ui.label(RichText::new(t("undo_history.empty")).color(theme::dim()));
    } else {
        list(ui, state, &history.redo, &history.undo);
    }
    ui.add_space(6.0);
    let busy = explorer.busy();
    hint(ui, state.picked, history.redo.len(), busy);
    if let Some(error) = explorer.undo_failure() {
        let text = tr("undo_history.hint_failed", &[("error", error)]);
        ui.add(Label::new(RichText::new(text).small().color(theme::error())).wrap());
    }
    buttons(ui, state.picked, busy)
}

fn keep_pick(state: &mut State, redo: usize, undo: usize) {
    let valid = match state.picked {
        Some(Pick::Redo(row)) => row < redo,
        Some(Pick::Undo(row)) => row < undo,
        None => true,
    };
    if !valid {
        state.picked = None;
    }
}

fn list(ui: &mut Ui, state: &mut State, redo: &[HistoryRow], undo: &[HistoryRow]) {
    ScrollArea::vertical()
        .max_height(LIST_HEIGHT)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if !redo.is_empty() {
                section(ui, t("undo_history.redo_stack"));
            }
            for (row, entry) in redo.iter().enumerate() {
                entry_row(ui, state, Pick::Redo(row), entry);
            }
            section(ui, t("undo_history.undo_stack"));
            for (row, entry) in undo.iter().enumerate() {
                entry_row(ui, state, Pick::Undo(row), entry);
            }
        });
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(title.to_uppercase())
            .small()
            .color(theme::dim()),
    );
}

fn entry_row(ui: &mut Ui, state: &mut State, pick: Pick, entry: &HistoryRow) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let selected = state.picked == Some(pick);
    response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, selected, &entry.label));
    paint_background(ui, rect, response.hovered(), selected);
    if pick == Pick::Undo(0) {
        paint_marker(ui, rect);
    }
    let ink = row_ink(pick, selected);
    let mut label = RichText::new(&entry.label).color(ink);
    if matches!(pick, Pick::Redo(_)) {
        label = label.italics();
    }
    let (label_rect, time_rect) = columns(rect);
    cell(ui, label_rect, label);
    cell(
        ui,
        time_rect,
        RichText::new(format_time(entry.at)).color(theme::dim()),
    );
    if response.clicked() {
        state.picked = Some(pick);
    }
}

fn row_ink(pick: Pick, selected: bool) -> eframe::egui::Color32 {
    match (pick, selected) {
        (_, true) => theme::selection_text(),
        (Pick::Redo(_), false) => theme::dim(),
        (Pick::Undo(_), false) => theme::text(),
    }
}

fn paint_background(ui: &Ui, rect: Rect, hovered: bool, selected: bool) {
    if selected {
        ui.painter().rect_filled(rect, 4, theme::selection_bg());
    } else if hovered {
        ui.painter().rect_filled(rect, 4, theme::panel_hi());
    }
}

/// Where the next undo starts: everything above the marker is undone.
fn paint_marker(ui: &Ui, rect: Rect) {
    let x = rect.left() + MARKER_WIDTH / 2.0;
    let stroke = Stroke::new(MARKER_WIDTH, theme::accent());
    ui.painter().vline(x, rect.y_range(), stroke);
}

fn columns(rect: Rect) -> (Rect, Rect) {
    let split = rect.left() + rect.width() * LABEL_SHARE;
    let label = Rect::from_min_max(
        pos2(rect.left() + CELL_PAD + MARKER_WIDTH, rect.top()),
        pos2(split, rect.bottom()),
    );
    let time = Rect::from_min_max(
        pos2(split, rect.top()),
        pos2(rect.right() - CELL_PAD, rect.bottom()),
    );
    (label, time)
}

fn cell(ui: &mut Ui, rect: Rect, text: RichText) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.centered_and_justified(|ui| {
            ui.add(Label::new(text).truncate());
        });
    });
}

fn hint(ui: &mut Ui, picked: Option<Pick>, redo_len: usize, busy: bool) {
    let text = hint_text(picked, redo_len, busy);
    ui.add(Label::new(RichText::new(text).small().color(theme::dim())).wrap());
}

fn hint_text(picked: Option<Pick>, redo_len: usize, busy: bool) -> String {
    if busy {
        return t("undo_history.hint_busy").to_owned();
    }
    match picked {
        Some(Pick::Undo(row)) => tn("undo_history.hint_undo", row as u64 + 1, &[]),
        Some(Pick::Redo(row)) => tn("undo_history.hint_redo", (redo_len - row) as u64, &[]),
        None => t("undo_history.hint_select").to_owned(),
    }
}

fn buttons(ui: &mut Ui, picked: Option<Pick>, busy: bool) -> Option<Step> {
    let mut step = None;
    button_row(ui, |ui| {
        let close = ui.add(controls::primary(t("button.close")));
        let redo = ui.add_enabled(
            !busy && matches!(picked, Some(Pick::Redo(_))),
            Button::new(t("undo_history.redo_to")),
        );
        let undo = ui.add_enabled(
            !busy && matches!(picked, Some(Pick::Undo(_))),
            Button::new(t("undo_history.undo_to")),
        );
        step = match picked {
            _ if close.clicked() => Some(Step::Close),
            Some(Pick::Redo(row)) if redo.clicked() => Some(Step::RedoTo(row)),
            Some(Pick::Undo(row)) if undo.clicked() => Some(Step::UndoTo(row)),
            _ => None,
        };
    });
    step
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_counts_the_entries_a_button_would_replay() {
        assert_eq!(hint_text(None, 0, false), t("undo_history.hint_select"));
        assert_eq!(
            hint_text(Some(Pick::Undo(0)), 0, false),
            "Undo 1 entry, down to the selection."
        );
        assert_eq!(
            hint_text(Some(Pick::Undo(2)), 0, false),
            "Undo 3 entries, down to the selection."
        );
        assert_eq!(
            hint_text(Some(Pick::Redo(0)), 3, false),
            "Redo 3 entries, up to the selection."
        );
        assert_eq!(
            hint_text(Some(Pick::Redo(2)), 3, false),
            "Redo 1 entry, up to the selection."
        );
        assert_eq!(
            hint_text(Some(Pick::Undo(0)), 0, true),
            t("undo_history.hint_busy")
        );
    }

    #[test]
    fn a_pick_beyond_the_lists_is_dropped() {
        let mut state = State {
            picked: Some(Pick::Undo(2)),
        };
        keep_pick(&mut state, 5, 3);
        assert_eq!(state.picked, Some(Pick::Undo(2)));
        keep_pick(&mut state, 5, 2);
        assert_eq!(state.picked, None);
    }
}
