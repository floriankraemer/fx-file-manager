//! The rule chain: one card per step and the "Add rule" menu.

use super::fields;
use super::widgets::{dim, icon_button};
use crate::theme;
use crate::views::controls;
use crate::views::icons::Icon;
use crate::views::icons::lucide;
use crate::views::{CONTENT_PADDING, menu};
use eframe::egui::{Align, Frame, Id, Layout, Popup, ScrollArea, Stroke, Ui};
use egui_theme::theme::BOX_RADIUS;
use egui_theme::widgets::Button;
use fx_app::bulk_rename::{Rule, Session, Step};
use fx_app::t;

const CARD_GAP: f32 = 8.0;

enum Edit {
    Up(usize),
    Down(usize),
    Delete(usize),
}

pub(super) fn show(ui: &mut Ui, session: &mut Session) {
    ui.heading(t("bulk_rename.ui.rules"));
    let failing = session.error().map(|error| error.step);
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            session.edit_chain(|chain| {
                let mut changed = cards(ui, &mut chain.steps, failing);
                changed |= add_rule(ui, &mut chain.steps);
                changed
            });
        });
}

fn cards(ui: &mut Ui, steps: &mut Vec<Step>, failing: Option<usize>) -> bool {
    if steps.is_empty() {
        ui.label(dim(t("bulk_rename.ui.rules_empty")));
    }
    let count = steps.len();
    let mut changed = false;
    let mut edit = None;
    for (index, step) in steps.iter_mut().enumerate() {
        let (card_changed, requested) = card(ui, index, count, step, failing == Some(index));
        changed |= card_changed;
        edit = edit.or(requested);
        ui.add_space(CARD_GAP);
    }
    changed | apply(steps, edit)
}

fn apply(steps: &mut Vec<Step>, edit: Option<Edit>) -> bool {
    match edit {
        Some(Edit::Up(i)) => steps.swap(i, i - 1),
        Some(Edit::Down(i)) => steps.swap(i, i + 1),
        Some(Edit::Delete(i)) => drop(steps.remove(i)),
        None => return false,
    }
    true
}

fn card(
    ui: &mut Ui,
    index: usize,
    count: usize,
    step: &mut Step,
    failing: bool,
) -> (bool, Option<Edit>) {
    let color = if failing {
        theme::error()
    } else {
        theme::border()
    };
    let mut changed = false;
    let mut edit = None;
    Frame::new()
        .fill(egui_theme::theme::colors(ui.ctx()).panel)
        .stroke(Stroke::new(1.0, color))
        .corner_radius(BOX_RADIUS)
        .inner_margin(CONTENT_PADDING)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            edit = card_header(ui, index, count, step, &mut changed);
            ui.add_enabled_ui(step.enabled, |ui| {
                let id = Id::unique(("bulk-rename-rule", index));
                changed |= fields::show(ui, id, &mut step.rule);
            });
        });
    (changed, edit)
}

fn card_header(
    ui: &mut Ui,
    index: usize,
    count: usize,
    step: &mut Step,
    changed: &mut bool,
) -> Option<Edit> {
    let mut edit = None;
    ui.horizontal(|ui| {
        let title = t(title_key(&step.rule));
        *changed |= controls::switch(ui, &mut step.enabled, title).changed();
        let layout = Layout::right_to_left(Align::Center);
        edit = ui
            .with_layout(layout, |ui| move_buttons(ui, index, count))
            .inner;
    });
    edit
}

fn move_buttons(ui: &mut Ui, index: usize, count: usize) -> Option<Edit> {
    let delete = icon_button(ui, Icon::CANCEL, t("bulk_rename.ui.delete_rule"), true);
    let down = icon_button(
        ui,
        Icon::CHEVRON_DOWN,
        t("bulk_rename.ui.move_down"),
        index + 1 < count,
    );
    let up = icon_button(ui, Icon::CHEVRON_UP, t("bulk_rename.ui.move_up"), index > 0);
    if delete.clicked() {
        return Some(Edit::Delete(index));
    }
    if down.clicked() {
        return Some(Edit::Down(index));
    }
    up.clicked().then_some(Edit::Up(index))
}

fn title_key(rule: &Rule) -> &'static str {
    match rule {
        Rule::Replace { .. } => "bulk_rename.ui.rule.replace",
        Rule::Insert { .. } => "bulk_rename.ui.rule.insert",
        Rule::Number { .. } => "bulk_rename.ui.rule.number",
        Rule::Case { .. } => "bulk_rename.ui.rule.case",
        Rule::ExtensionCase { .. } => "bulk_rename.ui.rule.extension_case",
    }
}

fn add_rule(ui: &mut Ui, steps: &mut Vec<Step>) -> bool {
    let button = ui.add(Button::new(t("bulk_rename.ui.add_rule")).icon(lucide::PLUS));
    let mut added = None;
    Popup::menu(&button).show(|ui| {
        for rule in Rule::defaults() {
            if menu::item(ui, lucide::PLUS, t(title_key(&rule)), "", true) {
                added = Some(rule);
            }
        }
    });
    let Some(rule) = added else {
        return false;
    };
    steps.push(Step::new(rule));
    true
}
