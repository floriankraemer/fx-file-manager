//! Drawing the rows of a tab.

use super::sharing;
use super::widgets::{CHOICE_WIDTH, LABEL_WIDTH, buttons_row, choice, label_cell};
use crate::theme;
use crate::views::controls::{self, Tone};
use crate::views::icons::{self, Icon};
use crate::views::modal::entered;
use eframe::egui::style::ScrollStyle;
use eframe::egui::{
    Button, Checkbox, CursorIcon, Frame, Grid, Label, Rect, RichText, Role, ScrollArea, Sense,
    Shape, Stroke, TextEdit, Ui, WidgetInfo, pos2, vec2,
};
use egui_theme::theme::BOX_RADIUS;
use egui_theme::widgets::Button as DesignButton;
use fx_app::{AccountRow, Check, Item, Press, Properties, Right, RightBox, Sid, Tri, t};

/// Room for the copy icon at the end of a value row.
const ICON_WIDTH: f32 = 20.0;
pub(super) const OCTAL_WIDTH: f32 = 72.0;
/// The failure list scrolls beyond this height.
const FAILURES_HEIGHT: f32 = 180.0;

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
        Item::Failures { rows } => return failures(ui, rows),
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
        Item::Attributes { checks, .. } => {
            if let Some(bit) = attributes(ui, checks) {
                properties.toggle_attribute(bit);
            }
        }
        Item::Accounts { rows } => {
            if let Some(sid) = accounts(ui, rows) {
                properties.select_account(&sid);
            }
        }
        Item::Rights { columns, rows } => {
            if let Some((right, allow)) = rights(ui, columns, rows) {
                properties.toggle_right(right, allow);
            }
        }
        Item::AddAccount => add_account(ui, properties),
        Item::Buttons(list) => {
            if let Some(press) = buttons(ui, list) {
                properties.press(press);
            }
        }
        // The rest only the Sharing tab has.
        _ => return sharing::row(ui, item, properties),
    }
    None
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).small().strong().color(theme::dim()));
    ui.separator();
}

pub(super) fn note(ui: &mut Ui, text: &str, error: bool) {
    let tone = if error { Tone::Error } else { Tone::Info };
    controls::notice(ui, tone, text);
    ui.add_space(8.0);
}

/// A small scrolling table of path and reason, then a button for the whole list.
/// Returns the text the user asked to copy.
fn failures(ui: &mut Ui, rows: &[(String, String)]) -> Option<String> {
    let line = Frame::new()
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(BOX_RADIUS)
        .inner_margin(crate::views::CONTENT_PADDING)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            failure_scroll(ui, rows)
        })
        .inner;
    let all = ui
        .add(DesignButton::new(t("props.unreadable_copy")))
        .clicked()
        .then(|| failure_text(rows));
    ui.add_space(8.0);
    line.or(all)
}

/// One `path<TAB>reason` per line.
fn failure_text(rows: &[(String, String)]) -> String {
    let lines: Vec<String> = rows
        .iter()
        .map(|(path, error)| format!("{path}\t{error}"))
        .collect();
    lines.join("\n")
}

fn failure_scroll(ui: &mut Ui, rows: &[(String, String)]) -> Option<String> {
    // A solid bar takes its own room and only shows when the list overflows.
    ui.spacing_mut().scroll = ScrollStyle::solid();
    ScrollArea::vertical()
        .max_height(FAILURES_HEIGHT)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            Grid::new("failures")
                .striped(true)
                .show(ui, |ui| failure_rows(ui, rows))
                .inner
        })
        .inner
}

fn failure_rows(ui: &mut Ui, rows: &[(String, String)]) -> Option<String> {
    let mut copied = None;
    for (path, error) in rows {
        copied = failure_row(ui, path, error).or(copied);
    }
    copied
}

/// The copy icon comes first. Returns the path when it was clicked.
fn failure_row(ui: &mut Ui, path: &str, error: &str) -> Option<String> {
    let (rect, icon) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
    let icon = icon
        .on_hover_cursor(CursorIcon::Copy)
        .on_hover_text(t("props.copy_tip"));
    icon.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            true,
            format!("{}: {path}", t("props.copy_tip")),
        )
    });
    let color = if icon.hovered() || icon.has_focus() {
        ui.visuals().strong_text_color()
    } else {
        theme::dim()
    };
    icons::glyph(ui, rect, Icon::COPY, color);
    ui.label(RichText::new(path).monospace());
    ui.label(RichText::new(error).color(theme::dim()));
    ui.end_row();
    icon.clicked().then(|| path.to_owned())
}

fn name_field(ui: &mut Ui, label: &str, properties: &mut Properties) {
    let mut submitted = false;
    ui.horizontal(|ui| {
        let label = label_cell(ui, label);
        let field = TextEdit::singleline(properties.name_draft()).desired_width(f32::INFINITY);
        let response = ui.add(controls::field(field)).labelled_by(label.id);
        submitted = entered(ui, &response);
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
        icons::glyph(ui, icon, Icon::COPY, theme::dim());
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
        let response = ui
            .add_enabled(enabled, controls::field(field))
            .labelled_by(label.id);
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
    let response = ui
        .add_enabled_ui(enabled, |ui| controls::switch(ui, &mut on, label))
        .inner;
    response.changed().then_some(on)
}

fn attributes(ui: &mut Ui, checks: &[(String, Check, bool)]) -> Option<u32> {
    ui.horizontal_wrapped(|ui| {
        let mut clicked = None;
        for (name, check, enabled) in checks {
            if state_box(ui, check.state, name, name, *enabled) {
                clicked = Some(check.bit);
            }
        }
        clicked
    })
    .inner
}

/// One selectable line per account. Returns the account clicked.
fn accounts(ui: &mut Ui, rows: &[AccountRow]) -> Option<Sid> {
    let mut clicked = None;
    for row in rows {
        let button = Button::selectable(row.selected, row.name.as_str())
            .right_text(RichText::new(&row.summary).color(theme::dim()))
            .truncate()
            .min_size(vec2(ui.available_width(), 0.0));
        if ui.add(button).clicked() {
            clicked = Some(row.sid.clone());
        }
    }
    clicked
}

/// Returns the right whose box was clicked, and whether it was the allow box.
fn rights(
    ui: &mut Ui,
    columns: &[String],
    rows: &[(String, Right, [RightBox; 2])],
) -> Option<(Right, bool)> {
    let grid = Grid::new("rights")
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
        for (name, right, boxes) in rows {
            let allow = rights_row(ui, columns, name, boxes);
            clicked = allow.map(|allow| (*right, allow)).or(clicked);
        }
        clicked
    })
    .inner
}

/// The first box of a row allows, the second denies.
fn rights_row(ui: &mut Ui, columns: &[String], name: &str, boxes: &[RightBox; 2]) -> Option<bool> {
    ui.label(name);
    let mut clicked = None;
    for ((column, right), allow) in columns.iter().zip(boxes).zip([true, false]) {
        let spoken = format!("{name} {column}");
        if state_box(ui, right.state, "", &spoken, right.enabled) {
            clicked = Some(allow);
        }
    }
    ui.end_row();
    clicked
}

fn add_account(ui: &mut Ui, properties: &mut Properties) {
    let mut add = false;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let label = label_cell(ui, t("props.sec.add_label"));
        let field = TextEdit::singleline(properties.account_draft()).desired_width(CHOICE_WIDTH);
        let response = ui.add(controls::field(field)).labelled_by(label.id);
        let submitted = entered(ui, &response);
        let idle = !properties.looking_up();
        let button = ui.add_enabled(idle, DesignButton::new(t("props.sec.add")));
        add = button.clicked() || submitted && idle;
        if !idle {
            controls::busy(ui);
        }
    });
    if let Some(error) = properties.account_error() {
        ui.colored_label(theme::error(), error);
    }
    if add {
        properties.add_account();
    }
}

fn buttons(ui: &mut Ui, list: &[(Press, String, bool)]) -> Option<Press> {
    buttons_row(ui, |ui| {
        let mut clicked = None;
        for (press, text, enabled) in list {
            if ui.add_enabled(*enabled, DesignButton::new(text)).clicked() {
                clicked = Some(*press);
            }
        }
        clicked
    })
}
