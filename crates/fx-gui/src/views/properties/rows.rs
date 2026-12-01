//! Drawing the rows of a tab.

use crate::theme;
use crate::views::icons::{self, Glyph};
use eframe::egui::{
    Align, Checkbox, CursorIcon, Frame, Grid, Key, Label, Layout, Rect, RichText, Role, Sense,
    Shape, Stroke, TextEdit, Ui, WidgetInfo, pos2, vec2,
};
use fx_app::{Item, Properties, Tri, t};

/// Wide enough for the longer translations of the labels.
const LABEL_WIDTH: f32 = 150.0;
/// Room for the copy icon at the end of a value row.
const ICON_WIDTH: f32 = 20.0;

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
        Item::Matrix { columns, rows } => matrix(ui, columns, rows),
        Item::Checks(checks) => check_list(ui, checks),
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

/// A box that only shows a state; editing is not offered yet.
fn state_box(ui: &mut Ui, state: Tri, text: &str, name: &str) {
    let mut checked = state == Tri::On;
    let mixed = state == Tri::Mixed;
    let checkbox = Checkbox::new(&mut checked, text).indeterminate(mixed);
    let response = ui.add_enabled(false, checkbox);
    // Boxes of a matrix have no text, so they are named for screen readers.
    response.widget_info(|| {
        let mut info = WidgetInfo::selected(Role::CheckBox, false, checked, name);
        info.selected = (!mixed).then_some(checked);
        info
    });
}

fn matrix(ui: &mut Ui, columns: &[String], rows: &[(String, Vec<Tri>)]) {
    Grid::new("matrix")
        .num_columns(columns.len() + 1)
        .min_col_width(72.0)
        .striped(true)
        .show(ui, |ui| {
            ui.label("");
            for column in columns {
                ui.label(RichText::new(column).color(theme::dim()));
            }
            ui.end_row();
            for (name, cells) in rows {
                matrix_row(ui, columns, name, cells);
            }
        });
}

fn matrix_row(ui: &mut Ui, columns: &[String], name: &str, cells: &[Tri]) {
    ui.label(name);
    for (column, &state) in columns.iter().zip(cells) {
        state_box(ui, state, "", &format!("{name} {column}"));
    }
    ui.end_row();
}

fn check_list(ui: &mut Ui, checks: &[(String, Tri)]) {
    ui.horizontal_wrapped(|ui| {
        for (name, state) in checks {
            state_box(ui, *state, name, name);
        }
    });
}
