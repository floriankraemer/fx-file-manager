//! The Context menu page: the entries of `settings.toml` with a form, and what comes from elsewhere.

use super::form::Form;
use crate::views::controls;
use crate::views::icons;
use eframe::egui::{self, RichText, TextEdit, Ui};
use egui_theme::icons::Icon;
use egui_theme::settings::rows::{Row, choice_row, info, line, toggle_row, warning};
use egui_theme::widgets::Button;
use fx_app::{Count, DEFAULT_MENU_ICON, EntryForm, MENU_ICONS, StoredEntry, t, tr};

const FIELD_WIDTH: f32 = 320.0;
const COMMAND_LINES: usize = 4;
/// Room beside an argument field for its remove button.
const REMOVE_WIDTH: f32 = 100.0;

/// The stored entries and the buttons that change the list.
pub(super) fn list_rows(ui: &mut Ui, f: &mut Form) {
    f.menu.sync(&f.draft.context_menu);
    line(ui, |ui| entry_list(ui, f));
    line(ui, |ui| {
        ui.horizontal_wrapped(|ui| list_buttons(ui, f));
    });
}

fn entry_list(ui: &mut Ui, f: &mut Form) {
    if f.draft.context_menu.is_empty() && !f.menu.is_new() {
        ui.label(RichText::new(t("menu_editor.empty")).weak());
    }
    let mut clicked = None;
    for (index, entry) in f.draft.context_menu.iter().enumerate() {
        let selected = f.menu.selected() == Some(index);
        if entry_line(ui, entry, selected) {
            clicked = Some(index);
        }
    }
    if f.menu.is_new() {
        let _ = ui.selectable_label(true, named(&f.menu.form.label));
    }
    if let Some(index) = clicked {
        f.menu.select(&f.draft.context_menu, index);
    }
}

fn entry_line(ui: &mut Ui, entry: &StoredEntry, selected: bool) -> bool {
    ui.horizontal(|ui| {
        if entry.entry().is_none() {
            let tint = egui_theme::theme::colors(ui.ctx()).warning;
            ui.add(egui_theme::icons::image(ui.ctx(), Icon::WARNING, 16.0).tint(tint));
        }
        ui.selectable_label(selected, named(entry.label()))
            .clicked()
    })
    .inner
}

fn named(label: &str) -> &str {
    match label.is_empty() {
        true => t("menu_editor.unnamed"),
        false => label,
    }
}

fn button(ui: &mut Ui, icon: Icon, key: &'static str, enabled: bool) -> bool {
    let button = Button::new(t(key)).icon(icon);
    ui.add_enabled(enabled, button).clicked()
}

fn list_buttons(ui: &mut Ui, f: &mut Form) {
    if button(ui, icons::lucide::PLUS, "menu_editor.add", true) {
        f.menu.add();
    }
    let selected = f.menu.selected();
    let removable = selected.is_some() || f.menu.is_new();
    if button(ui, Icon::DISCARD, "menu_editor.remove", removable) {
        f.menu.remove(&mut f.draft.context_menu);
    }
    let up = selected.is_some_and(|i| i > 0);
    if button(ui, Icon::CHEVRON_UP, "menu_editor.up", up) {
        f.menu.move_selected(f.draft, true);
    }
    let down = selected.is_some_and(|i| i + 1 < f.draft.context_menu.len());
    if button(ui, Icon::CHEVRON_DOWN, "menu_editor.down", down) {
        f.menu.move_selected(f.draft, false);
    }
    if button(ui, Icon::OPEN_WITH, "menu_editor.open_file", true) {
        *f.open_settings_file = true;
    }
}

/// The form of the selected entry; a change is stored as soon as the entry is valid.
pub(super) fn entry_rows(ui: &mut Ui, f: &mut Form) {
    if f.menu.has_form() {
        let before = f.menu.form.clone();
        form_rows(ui, &mut f.menu.form);
        if f.menu.form != before {
            f.menu.commit(&mut f.draft.context_menu);
        }
    } else if f.menu.selected().is_none() {
        info(ui, t("menu_editor.select"));
    }
    if let Some(problem) = f.menu.problem() {
        warning(ui, &problem.message());
    }
    if f.menu.is_new() {
        info(ui, t("menu_editor.unsaved"));
    }
}

fn form_rows(ui: &mut Ui, form: &mut EntryForm) {
    name_rows(ui, form);
    match_rows(ui, form);
    command_rows(ui, form);
}

fn text_row(ui: &mut Ui, row: Row, value: &mut String) {
    row.show(ui, FIELD_WIDTH, |ui, name| {
        let width = FIELD_WIDTH.min(ui.available_width());
        let field = TextEdit::singleline(value).desired_width(width);
        ui.add(controls::field(field)).labelled_by(name);
    });
}

fn name_rows(ui: &mut Ui, form: &mut EntryForm) {
    text_row(ui, Row::new(t("menu_editor.label")), &mut form.label);
    line(ui, |ui| {
        ui.label(t("menu_editor.labels"));
    });
    for (language, label) in &mut form.labels {
        text_row(ui, Row::new(language.native_name()).sub(), label);
    }
    icon_row(ui, &mut form.icon);
    text_row(ui, Row::new(t("menu_editor.group")), &mut form.group);
}

/// An unknown icon name is kept until another one is picked.
fn icon_row(ui: &mut Ui, icon: &mut String) {
    let known = MENU_ICONS.iter().find(|name| **name == icon.as_str());
    let before = known.copied().unwrap_or_default();
    let mut picked = before;
    let mut options = vec![("", t("menu_editor.icon_default").to_owned())];
    options.extend(MENU_ICONS.map(|name| (name, name.to_owned())));
    let shown = known.copied().unwrap_or(DEFAULT_MENU_ICON);
    let row = Row::new(t("menu_editor.icon")).icon(icons::menu_entry(shown));
    choice_row(ui, row, "menu-icon", &mut picked, &options);
    if picked != before {
        picked.clone_into(icon);
    }
}

fn checks(ui: &mut Ui, key: &'static str, boxes: [(&mut bool, &'static str); 3]) {
    Row::new(t(key)).show(ui, FIELD_WIDTH, |ui, _| {
        ui.horizontal_wrapped(|ui| {
            for (on, name) in boxes {
                ui.checkbox(on, t(name));
            }
        });
    });
}

fn match_rows(ui: &mut Ui, form: &mut EntryForm) {
    let kinds = [
        (&mut form.file, "menu_editor.files"),
        (&mut form.dir, "menu_editor.folders"),
        (&mut form.background, "menu_editor.background"),
    ];
    checks(ui, "menu_editor.applies_to", kinds);
    let ext = Row::new(t("menu_editor.ext")).help(t("menu_editor.ext_note"));
    text_row(ui, ext, &mut form.ext);
    text_row(ui, Row::new(t("menu_editor.glob")), &mut form.glob);
    let counts = Count::ALL.map(|count| (count, count_text(count).to_owned()));
    let row = Row::new(t("menu_editor.count"));
    choice_row(ui, row, "menu-count", &mut form.count, &counts);
    let systems = [
        (&mut form.linux, "menu_editor.linux"),
        (&mut form.windows, "menu_editor.windows"),
        (&mut form.macos, "menu_editor.macos"),
    ];
    checks(ui, "menu_editor.os", systems);
}

fn count_text(count: Count) -> &'static str {
    match count {
        Count::Any => t("menu_editor.count_any"),
        Count::One => t("menu_editor.count_one"),
        Count::Many => t("menu_editor.count_many"),
    }
}

fn command_rows(ui: &mut Ui, form: &mut EntryForm) {
    let row = Row::new(t("menu_editor.command")).help(t("menu_editor.command_note"));
    let script = form.shell && form.command.len() <= 1;
    let lines = if script { COMMAND_LINES } else { 1 };
    row.show(ui, FIELD_WIDTH, |ui, name| {
        ui.vertical(|ui| argument_fields(ui, name, &mut form.command, lines));
    });
    let shell = Row::new(t("menu_editor.shell")).help(t("menu_editor.shell_note"));
    toggle_row(ui, shell, &mut form.shell);
    let wait = Row::new(t("menu_editor.wait")).help(t("menu_editor.wait_note"));
    toggle_row(ui, wait, &mut form.wait);
}

/// One field each, because an argument may be empty or span lines.
fn argument_fields(ui: &mut Ui, name: egui::Id, command: &mut Vec<String>, lines: usize) {
    if command.is_empty() {
        command.push(String::new());
    }
    let width = FIELD_WIDTH.min(ui.available_width()) - REMOVE_WIDTH;
    let mut removed = None;
    for (index, argument) in command.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let field = TextEdit::multiline(argument)
                .font(egui::TextStyle::Monospace)
                .desired_rows(lines)
                .desired_width(width);
            ui.add(field).labelled_by(name);
            if index > 0 && button(ui, Icon::DISCARD, "menu_editor.remove", true) {
                removed = Some(index);
            }
        });
    }
    if let Some(index) = removed {
        command.remove(index);
    }
    if button(ui, icons::lucide::PLUS, "menu_editor.add_argument", true) {
        command.push(String::new());
    }
}

/// Read-only: the drop-in entries with their file, and everything that was skipped while loading.
pub(super) fn other_rows(ui: &mut Ui, f: &mut Form) {
    let (explorer, language) = (f.explorer, f.draft.language);
    line(ui, |ui| {
        ui.label(t("menu_editor.drop_ins"));
        let mut drop_ins = explorer
            .menu_entries()
            .iter()
            .filter_map(|loaded| Some((&loaded.entry, loaded.drop_in.as_deref()?)))
            .peekable();
        if drop_ins.peek().is_none() {
            ui.label(RichText::new(t("menu_editor.no_drop_ins")).weak());
        }
        for (entry, file) in drop_ins {
            let values = [("label", entry.display_label(language)), ("file", file)];
            ui.label(tr("menu_editor.drop_in", &values));
        }
    });
    for skipped in explorer.menu_warnings() {
        warning(ui, &skipped.message());
    }
}
