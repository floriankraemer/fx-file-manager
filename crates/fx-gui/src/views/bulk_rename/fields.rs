//! The fields of each rule kind.

use super::token::template_field;
use super::widgets::dim;
use crate::views::controls::{self, choice};
use eframe::egui::{DragValue, Grid, Id, TextEdit, Ui};
use fx_app::bulk_rename::{CaseMode, ExtCase, InsertAt, NumberMode, Rule};
use fx_app::t;

const MAX_DIGITS: u8 = 18;
const SEPARATOR_WIDTH: f32 = 70.0;

/// The fields of `rule`. True when one changed.
pub(super) fn show(ui: &mut Ui, id: Id, rule: &mut Rule) -> bool {
    match rule {
        Rule::Replace { .. } => replace(ui, id, rule),
        Rule::Insert { .. } => insert(ui, id, rule),
        Rule::Number { .. } => number(ui, rule),
        Rule::Case { .. } => case(ui, rule),
        Rule::ExtensionCase { .. } => extension_case(ui, rule),
    }
}

fn replace(ui: &mut Ui, id: Id, rule: &mut Rule) -> bool {
    let Rule::Replace {
        find,
        replace,
        regex,
        case_sensitive,
        first_only,
        include_ext,
    } = rule
    else {
        return false;
    };
    ui.label(dim(t("bulk_rename.ui.find")));
    let find = TextEdit::singleline(find).desired_width(f32::INFINITY);
    let mut changed = ui.add(controls::field(find)).changed();
    ui.label(dim(t("bulk_rename.ui.replace_with")));
    changed |= template_field(ui, id.with("with"), replace);
    ui.horizontal_wrapped(|ui| {
        for (on, key) in [
            (regex, "bulk_rename.ui.regex"),
            (case_sensitive, "bulk_rename.ui.match_case"),
            (first_only, "bulk_rename.ui.first_only"),
            (include_ext, "bulk_rename.ui.include_ext"),
        ] {
            changed |= controls::switch(ui, on, t(key)).changed();
        }
    });
    changed
}

fn insert(ui: &mut Ui, id: Id, rule: &mut Rule) -> bool {
    let Rule::Insert { text, at } = rule else {
        return false;
    };
    ui.label(dim(t("bulk_rename.ui.text")));
    let mut changed = template_field(ui, id.with("text"), text);
    let options = [
        (InsertAt::Start, t("bulk_rename.ui.at_start")),
        (InsertAt::End, t("bulk_rename.ui.at_end")),
    ];
    changed |= choice(ui, at, &options);
    changed
}

fn number(ui: &mut Ui, rule: &mut Rule) -> bool {
    let Rule::Number {
        mode,
        start,
        step,
        digits,
        separator,
    } = rule
    else {
        return false;
    };
    let options = [
        (NumberMode::Start, t("bulk_rename.ui.at_start")),
        (NumberMode::End, t("bulk_rename.ui.at_end")),
        (
            NumberMode::ReplaceName,
            t("bulk_rename.ui.number_replace_name"),
        ),
    ];
    let mut changed = choice(ui, mode, &options);
    changed |= counters(ui, start, step, digits, separator);
    changed
}

/// A grid, so that every name stays beside its field whatever the language.
fn counters(
    ui: &mut Ui,
    start: &mut u64,
    step: &mut u64,
    digits: &mut u8,
    separator: &mut String,
) -> bool {
    let mut changed = false;
    Grid::new("bulk-rename-counters")
        .num_columns(4)
        .show(ui, |ui| {
            ui.label(dim(t("bulk_rename.ui.start_at")));
            changed |= ui.add(DragValue::new(start)).changed();
            ui.label(dim(t("bulk_rename.ui.step")));
            changed |= ui.add(DragValue::new(step)).changed();
            ui.end_row();
            ui.label(dim(t("bulk_rename.ui.digits")));
            changed |= ui
                .add(DragValue::new(digits).range(0..=MAX_DIGITS))
                .changed();
            ui.label(dim(t("bulk_rename.ui.separator")));
            let field = TextEdit::singleline(separator).desired_width(SEPARATOR_WIDTH);
            changed |= ui.add(controls::field(field)).changed();
            ui.end_row();
        });
    changed
}

fn case(ui: &mut Ui, rule: &mut Rule) -> bool {
    let Rule::Case { mode, include_ext } = rule else {
        return false;
    };
    let options = [
        (CaseMode::Lower, t("bulk_rename.ui.case.lower")),
        (CaseMode::Upper, t("bulk_rename.ui.case.upper")),
        (CaseMode::Title, t("bulk_rename.ui.case.title")),
        (CaseMode::Sentence, t("bulk_rename.ui.case.sentence")),
    ];
    let mut changed = choice(ui, mode, &options);
    changed |= controls::switch(ui, include_ext, t("bulk_rename.ui.include_ext")).changed();
    changed
}

fn extension_case(ui: &mut Ui, rule: &mut Rule) -> bool {
    let Rule::ExtensionCase { mode } = rule else {
        return false;
    };
    let options = [
        (ExtCase::Lower, t("bulk_rename.ui.case.lower")),
        (ExtCase::Upper, t("bulk_rename.ui.case.upper")),
    ];
    choice(ui, mode, &options)
}
