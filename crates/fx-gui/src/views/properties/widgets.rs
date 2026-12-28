//! Pieces the rows of several tabs are built from.

use crate::theme;
use eframe::egui::{Align, Label, Layout, Response, RichText, Ui, vec2};
use egui_theme::theme::CONTROL_HEIGHT;

/// Wide enough for the longer translations of the labels.
pub(super) const LABEL_WIDTH: f32 = 150.0;
pub(super) const CHOICE_WIDTH: f32 = 180.0;

/// The dimmed label column; returns the label's response.
pub(super) fn label_cell(ui: &mut Ui, label: &str) -> Response {
    cell(ui, label, ui.spacing().interact_size.y, Align::Min)
}

/// The label of a row with a control, centred on it.
pub(super) fn control_label(ui: &mut Ui, label: &str) -> Response {
    cell(ui, label, CONTROL_HEIGHT, Align::Center)
}

fn cell(ui: &mut Ui, label: &str, height: f32, align: Align) -> Response {
    let size = vec2(LABEL_WIDTH, height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(align), |ui| {
        ui.set_min_width(LABEL_WIDTH);
        let text = RichText::new(label).color(theme::dim());
        ui.add(Label::new(text).wrap().selectable(false))
    })
    .inner
}

/// A list to pick from. Returns the id of the entry picked.
pub(super) fn choice(
    ui: &mut Ui,
    label: &str,
    value: &str,
    choices: &[(u32, String)],
    enabled: bool,
    hint: Option<&str>,
) -> Option<u32> {
    ui.horizontal(|ui| {
        let label = control_label(ui, label);
        let combo = crate::views::controls::combo("choice")
            .width(CHOICE_WIDTH)
            .selected_text(value);
        let shown = ui.add_enabled_ui(enabled, |ui| {
            combo.show_ui(ui, |ui| entries(ui, value, choices))
        });
        shown.inner.response.labelled_by(label.id);
        if let Some(hint) = hint {
            ui.label(RichText::new(hint).small().color(theme::dim()));
        }
        shown.inner.inner.flatten()
    })
    .inner
}

fn entries(ui: &mut Ui, value: &str, choices: &[(u32, String)]) -> Option<u32> {
    let mut picked = None;
    for (id, text) in choices {
        if ui.selectable_label(text == value, text).clicked() {
            picked = Some(*id);
        }
    }
    picked
}

/// The spacing every row of buttons has.
pub(super) fn buttons_row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(8.0);
    ui.horizontal_wrapped(add).inner
}
