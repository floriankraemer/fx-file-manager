//! Drawing the rows of a tab.

use crate::theme;
use crate::views::icons::{self, Glyph};
use eframe::egui::{
    Align, Checkbox, ComboBox, CursorIcon, Frame, Grid, Key, Label, Layout, Rect, RichText, Role,
    Sense, Shape, Stroke, TextEdit, Ui, WidgetInfo, pos2, vec2,
};
use fx_app::{Check, Item, Properties, Tri, t};

/// Wide enough for the longer translations of the labels.
const LABEL_WIDTH: f32 = 150.0;
/// Room for the copy icon at the end of a value row.
const ICON_WIDTH: f32 = 20.0;
const CHOICE_WIDTH: f32 = 180.0;
const OCTAL_WIDTH: f32 = 72.0;

/// Draws `items`. Returns the value of the row the user asked to copy.
pub(super) fn show(ui: &mut Ui, items: &[Item], properties: &mut Properties) -> Option<String> {
    let mut copied = None;
    for (index, item) in items.iter().enumerate() {
        let clicked = ui.push_id(index, |ui| row(ui, item, properties)).inner;
        copied = clicked.or(copied);
    }
    copied
}

fn row(ui: &mut Ui, item: &Item, properties: &mut Properties) -> Option<String> {
    match item {
        Item::Heading(text) => heading(ui, text),
        Item::Note { text, error } => note(ui, text, *error),
        Item::Name { label, .. } => name_field(ui, label, properties),
        Item::Value { label, value, mono } => {
            return value_row(ui, label, value, *mono).then(|| value.clone());
        }
        Item::Matrix {
            columns,
            rows,
            enabled,
        } => {
            if let Some(bit) = matrix(ui, columns, rows, *enabled) {
                properties.toggle(bit);
            }
        }
        Item::Checks { checks, enabled } => {
            if let Some(bit) = check_list(ui, checks, *enabled) {
                properties.toggle(bit);
            }
        }
        Item::Choice {
            label,
            value,
            choices,
            enabled,
            hint,
        } => {
            let hint = hint.as_deref();
            if let Some(id) = choice(ui, label, value, choices, *enabled, hint) {
                properties.choose_group(id);
            }
        }
        Item::Octal {
            label,
            value,
            error,
            enabled,
        } => {
            if let Some(text) = octal(ui, label, value, error.as_deref(), *enabled) {
                properties.type_octal(&text);
            }
        }
        Item::Toggle {
            label,
            checked,
            enabled,
        } => {
            if let Some(on) = toggle(ui, label, *checked, *enabled) {
                properties.set_recursive(on);
            }
        }
    }
    None
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).small().strong().color(theme::dim()));
    ui.separator();
}

pub(super) fn note(ui: &mut Ui, text: &str, error: bool) {
    let color = if error { theme::error() } else { theme::dim() };
    Frame::new()
        .stroke(Stroke::new(1.0, color))
        .corner_radius(6)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(Label::new(RichText::new(text).color(color)).wrap());
        });
    ui.add_space(8.0);
}

/// The dimmed label column; returns the label's response.
fn label_cell(ui: &mut Ui, label: &str) -> eframe::egui::Response {
    let size = vec2(LABEL_WIDTH, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Min), |ui| {
        ui.set_min_width(LABEL_WIDTH);
        let text = RichText::new(label).color(theme::dim());
        ui.add(Label::new(text).wrap().selectable(false))
    })
    .inner
}

fn name_field(ui: &mut Ui, label: &str, properties: &mut Properties) {
    let mut submitted = false;
    ui.horizontal(|ui| {
        let label = label_cell(ui, label);
        let field = TextEdit::singleline(properties.name_draft()).desired_width(f32::INFINITY);
        let response = ui.add(field).labelled_by(label.id);
        submitted = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    });
    if let Some(error) = properties.name_error() {
        ui.colored_label(theme::error(), error);
    }
    if submitted {
        properties.apply();
    }
}

/// A row that is clicked, or entered while focused, to copy its value. Returns true then.
fn value_row(ui: &mut Ui, label: &str, value: &str, mono: bool) -> bool {
    let background = ui.painter().add(Shape::Noop);
    let width = (ui.available_width() - LABEL_WIDTH - ICON_WIDTH - 16.0).max(80.0);
    let drawn = ui.horizontal_top(|ui| {
        label_cell(ui, label);
        ui.vertical(|ui| {
            ui.set_width(width);
            let text = RichText::new(value);
            let text = if mono { text.monospace() } else { text };
            ui.add(Label::new(text).wrap().selectable(false));
        });
    });
    let mut rect = drawn.response.rect;
    rect.max.x = ui.max_rect().max.x;
    let response = ui
        .interact(rect, ui.scope_id().with("value"), Sense::click())
        .on_hover_cursor(CursorIcon::Copy)
        .on_hover_text(t("props.copy_tip"));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{label}: {value}")));
    if response.hovered() || response.has_focus() {
        let fill = Shape::rect_filled(rect.expand2(vec2(4.0, 1.0)), 4.0, theme::panel_hi());
        ui.painter().set(background, fill);
        let center = pos2(rect.right() - ICON_WIDTH / 2.0, rect.center().y);
        let icon = Rect::from_center_size(center, vec2(16.0, 16.0));
        icons::glyph(ui, icon, Glyph::Copy, theme::dim());
    }
    response.clicked()
}

/// The box of one bit. Returns true when clicked.
fn state_box(ui: &mut Ui, state: Tri, text: &str, name: &str, enabled: bool) -> bool {
    let mut checked = state == Tri::On;
    let mixed = state == Tri::Mixed;
    let checkbox = Checkbox::new(&mut checked, text).indeterminate(mixed);
    let response = ui.add_enabled(enabled, checkbox);
    // Boxes of a matrix have no text, so they are named for screen readers.
    response.widget_info(|| {
        let mut info = WidgetInfo::selected(Role::CheckBox, enabled, checked, name);
        info.selected = (!mixed).then_some(state == Tri::On);
        info
    });
    response.clicked()
}

/// Returns the bit whose box was clicked.
fn matrix(
    ui: &mut Ui,
    columns: &[String],
    rows: &[(String, Vec<Check>)],
    enabled: bool,
) -> Option<u32> {
    let grid = Grid::new("matrix")
        .num_columns(columns.len() + 1)
        .min_col_width(72.0)
        .striped(true);
    grid.show(ui, |ui| {
        ui.label("");
        for column in columns {
            ui.label(RichText::new(column).color(theme::dim()));
        }
        ui.end_row();
        let mut clicked = None;
        for (name, cells) in rows {
            clicked = matrix_row(ui, columns, name, cells, enabled).or(clicked);
        }
        clicked
    })
    .inner
}

fn matrix_row(
    ui: &mut Ui,
    columns: &[String],
    name: &str,
    cells: &[Check],
    enabled: bool,
) -> Option<u32> {
    ui.label(name);
    let mut clicked = None;
    for (column, check) in columns.iter().zip(cells) {
        let spoken = format!("{name} {column}");
        if state_box(ui, check.state, "", &spoken, enabled) {
            clicked = Some(check.bit);
        }
    }
    ui.end_row();
    clicked
}

fn check_list(ui: &mut Ui, checks: &[(String, Check)], enabled: bool) -> Option<u32> {
    ui.horizontal_wrapped(|ui| {
        let mut clicked = None;
        for (name, check) in checks {
            if state_box(ui, check.state, name, name, enabled) {
                clicked = Some(check.bit);
            }
        }
        clicked
    })
    .inner
}

/// A list to pick from. Returns the id of the entry picked.
fn choice(
    ui: &mut Ui,
    label: &str,
    value: &str,
    choices: &[(u32, String)],
    enabled: bool,
    hint: Option<&str>,
) -> Option<u32> {
    ui.horizontal(|ui| {
        let label = label_cell(ui, label);
        let combo = ComboBox::from_id_salt("choice")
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

/// Returns the text when the user changed it.
fn octal(
    ui: &mut Ui,
    label: &str,
    value: &str,
    error: Option<&str>,
    enabled: bool,
) -> Option<String> {
    let mut text = value.to_owned();
    let changed = ui.horizontal(|ui| {
        let label = label_cell(ui, label);
        let field = TextEdit::singleline(&mut text)
            .desired_width(OCTAL_WIDTH)
            .hint_text(t("props.mixed"));
        let response = ui.add_enabled(enabled, field).labelled_by(label.id);
        response.changed()
    });
    if let Some(error) = error {
        ui.colored_label(theme::error(), error);
    }
    changed.inner.then_some(text)
}

/// Returns the new state when clicked.
fn toggle(ui: &mut Ui, label: &str, checked: bool, enabled: bool) -> Option<bool> {
    let mut on = checked;
    ui.add_space(8.0);
    let response = ui.add_enabled(enabled, Checkbox::new(&mut on, label));
    response.changed().then_some(on)
}
