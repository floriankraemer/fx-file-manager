//! The rows only the Sharing tab has.

use super::widgets::{CHOICE_WIDTH, buttons_row, choice, label_cell};
use crate::theme;
use crate::views::controls;
use crate::views::modal::entered;
use eframe::egui::{Button, RichText, TextEdit, Ui};
use egui_theme::widgets::Button as DesignButton;
use fx_app::{Field, Item, Properties, Switch, t};

/// Draws a row of the Sharing tab; returns the value the user asked to copy.
pub(super) fn row(ui: &mut Ui, item: &Item, properties: &mut Properties) -> Option<String> {
    match item {
        Item::Switch {
            which,
            label,
            checked,
            enabled,
        } => switch(ui, *which, label, *checked, *enabled, properties),
        Item::Field {
            which,
            label,
            value,
            error,
        } => field(ui, *which, label, value, error.as_deref(), properties),
        Item::Members { rows } => members(ui, rows, properties),
        Item::Level {
            label,
            value,
            choices,
        } => level(ui, label, value, choices, properties),
        Item::AddMember => add_member(ui, properties),
        Item::CopyButton { label, value } => return copy_button(ui, label, value),
        _ => {}
    }
    None
}

fn switch(
    ui: &mut Ui,
    which: Switch,
    label: &str,
    checked: bool,
    enabled: bool,
    properties: &mut Properties,
) {
    let mut on = checked;
    let response = ui
        .add_enabled_ui(enabled, |ui| controls::switch(ui, &mut on, label))
        .inner;
    if response.changed() {
        properties.switch(which, on);
    }
}

fn field(
    ui: &mut Ui,
    which: Field,
    label: &str,
    value: &str,
    error: Option<&str>,
    properties: &mut Properties,
) {
    let mut text = value.to_owned();
    let changed = ui.horizontal(|ui| {
        let label = label_cell(ui, label);
        let field = TextEdit::singleline(&mut text).desired_width(f32::INFINITY);
        ui.add(controls::field(field))
            .labelled_by(label.id)
            .changed()
    });
    if let Some(error) = error {
        ui.colored_label(theme::error(), error);
    }
    if changed.inner {
        properties.type_share(which, &text);
    }
}

/// One selectable line per account of the share.
fn members(ui: &mut Ui, rows: &[(String, String, bool)], properties: &mut Properties) {
    for (name, level, selected) in rows {
        let button = Button::selectable(*selected, name.as_str())
            .right_text(RichText::new(level).color(theme::dim()))
            .truncate()
            .min_size([ui.available_width(), 0.0].into());
        if ui.add(button).clicked() {
            properties.select_member(name);
        }
    }
}

fn level(
    ui: &mut Ui,
    label: &str,
    value: &str,
    choices: &[(u32, String)],
    properties: &mut Properties,
) {
    let enabled = !properties.applying();
    if let Some(id) = choice(ui, label, value, choices, enabled, None) {
        properties.set_member_access(id);
    }
}

fn add_member(ui: &mut Ui, properties: &mut Properties) {
    let mut add = false;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let label = label_cell(ui, t("props.share.add_label"));
        let field = TextEdit::singleline(properties.member_draft()).desired_width(CHOICE_WIDTH);
        let response = ui.add(controls::field(field)).labelled_by(label.id);
        let submitted = entered(ui, &response);
        add = ui.add(DesignButton::new(t("props.share.add"))).clicked() || submitted;
    });
    if let Some(error) = properties.member_error() {
        ui.colored_label(theme::error(), error);
    }
    if add {
        properties.add_member();
    }
}

/// Returns the value when the button asks to copy it.
fn copy_button(ui: &mut Ui, label: &str, value: &str) -> Option<String> {
    buttons_row(ui, |ui| ui.add(DesignButton::new(label)).clicked()).then(|| value.to_owned())
}
