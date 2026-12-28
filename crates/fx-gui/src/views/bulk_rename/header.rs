//! The dialog header: title, preset controls and close button.

use super::widgets::{dim, icon_button};
use crate::views::controls;
use crate::views::icons::Icon;
use eframe::egui::{Align, ComboBox, Key, Layout, TextEdit, Ui};
use egui_theme::widgets::Button;
use fx_app::bulk_rename::Session;
use fx_app::{Explorer, Preset, t, tn, tr};

/// The preset question the header is asking, if any.
pub(super) enum Prompt {
    Name(String),
    Replace(String),
}

enum Choice {
    Load(Preset),
    Unload,
    Save,
    Delete,
    Confirm(String),
    Dismiss,
}

/// True when the user asked to close the dialog.
pub(super) fn show(
    ui: &mut Ui,
    session: &mut Session,
    prompt: &mut Option<Prompt>,
    explorer: &mut Explorer,
) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        let count = session.counts().all as u64;
        ui.heading(tn("bulk_rename.ui.title", count, &[]));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            close = icon_button(ui, Icon::CANCEL, t("bulk_rename.ui.close"), true).clicked();
        });
    });
    let action = ui
        .horizontal_wrapped(|ui| controls(ui, session, prompt, explorer))
        .inner;
    apply(action, session, prompt, explorer);
    close
}

fn controls(
    ui: &mut Ui,
    session: &Session,
    prompt: &mut Option<Prompt>,
    explorer: &Explorer,
) -> Option<Choice> {
    ui.label(dim(t("bulk_rename.ui.preset")));
    match prompt {
        Some(Prompt::Name(text)) => name_prompt(ui, text),
        Some(Prompt::Replace(name)) => replace_prompt(ui, name),
        None => preset_controls(ui, session, explorer),
    }
}

fn preset_controls(ui: &mut Ui, session: &Session, explorer: &Explorer) -> Option<Choice> {
    let picked = preset_combo(ui, session.preset(), explorer);
    let save = ui
        .add(Button::new(t("bulk_rename.ui.preset_save")))
        .clicked();
    let delete = ui
        .add_enabled(
            session.preset().is_some(),
            Button::new(t("bulk_rename.ui.preset_delete")),
        )
        .clicked();
    if save {
        return Some(Choice::Save);
    }
    delete.then_some(Choice::Delete).or(picked)
}

fn preset_combo(ui: &mut Ui, current: Option<&str>, explorer: &Explorer) -> Option<Choice> {
    let mut picked = None;
    ComboBox::from_id_salt("bulk-rename-preset")
        .selected_text(current.unwrap_or(t("bulk_rename.ui.preset_none")))
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(current.is_none(), t("bulk_rename.ui.preset_none"))
                .clicked()
            {
                picked = Some(Choice::Unload);
            }
            for preset in &explorer.settings().bulk_rename.presets {
                let chosen = current == Some(preset.name.as_str());
                if ui.selectable_label(chosen, &preset.name).clicked() {
                    picked = Some(Choice::Load(preset.clone()));
                }
            }
        });
    picked
}

fn name_prompt(ui: &mut Ui, text: &mut String) -> Option<Choice> {
    let edit = TextEdit::singleline(text)
        .hint_text(t("bulk_rename.ui.preset_name"))
        .desired_width(180.0);
    let field = ui.add(controls::field(edit));
    field.request_focus();
    let named = !text.trim().is_empty();
    let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    let save = ui.add_enabled(named, controls::primary(t("bulk_rename.ui.save")));
    let cancel = ui.add(Button::new(t("button.cancel")));
    if named && (save.clicked() || entered) {
        return Some(Choice::Confirm(text.trim().to_owned()));
    }
    cancel.clicked().then_some(Choice::Dismiss)
}

fn replace_prompt(ui: &mut Ui, name: &str) -> Option<Choice> {
    ui.label(tr("bulk_rename.ui.preset_replace", &[("name", name)]));
    let replace = ui
        .add(controls::primary(t(
            "bulk_rename.ui.preset_replace_confirm",
        )))
        .clicked();
    let cancel = ui.add(Button::new(t("button.cancel"))).clicked();
    if replace {
        return Some(Choice::Confirm(name.to_owned()));
    }
    cancel.then_some(Choice::Dismiss)
}

fn apply(
    action: Option<Choice>,
    session: &mut Session,
    prompt: &mut Option<Prompt>,
    explorer: &mut Explorer,
) {
    match action {
        Some(Choice::Load(preset)) => session.apply_preset(&preset),
        Some(Choice::Unload) => session.forget_preset(),
        Some(Choice::Save) => {
            *prompt = Some(Prompt::Name(session.preset().unwrap_or("").to_owned()))
        }
        Some(Choice::Delete) => delete(session, explorer),
        Some(Choice::Confirm(name)) => confirm(name, session, prompt, explorer),
        Some(Choice::Dismiss) => *prompt = None,
        None => {}
    }
}

fn confirm(
    name: String,
    session: &mut Session,
    prompt: &mut Option<Prompt>,
    explorer: &mut Explorer,
) {
    let exists = explorer.settings().bulk_rename.preset(&name).is_some();
    if exists && matches!(prompt, Some(Prompt::Name(_))) {
        *prompt = Some(Prompt::Replace(name));
        return;
    }
    let mut settings = explorer.settings().clone();
    settings.bulk_rename.save_preset(&name, session.chain());
    explorer.set_settings(settings);
    session.set_preset(&name);
    *prompt = None;
}

fn delete(session: &mut Session, explorer: &mut Explorer) {
    let Some(name) = session.preset().map(str::to_owned) else {
        return;
    };
    let mut settings = explorer.settings().clone();
    settings.bulk_rename.delete_preset(&name);
    explorer.set_settings(settings);
    session.forget_preset();
}
