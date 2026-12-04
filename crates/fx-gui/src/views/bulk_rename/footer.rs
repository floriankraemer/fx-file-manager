//! The dialog footer: problems or the pattern error, Reset, Cancel and the primary rename button.

use super::Outcome;
use crate::theme;
use eframe::egui::{Align, Button, Layout, RichText, Ui};
use fx_app::bulk_rename::Session;
use fx_app::{t, tn};

pub(super) fn show(ui: &mut Ui, session: &mut Session) -> Outcome {
    let outcome = buttons(ui, session);
    message(ui, session);
    outcome
}

fn buttons(ui: &mut Ui, session: &mut Session) -> Outcome {
    let ready = session.ready();
    let label = tn("bulk_rename.ui.title", session.renamable() as u64, &[]);
    let mut outcome = Outcome::Open;
    ui.horizontal(|ui| {
        if ui.button(t("bulk_rename.ui.reset")).clicked() {
            session.reset();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            outcome = primary_and_cancel(ui, &label, ready);
        });
    });
    outcome
}

fn primary_and_cancel(ui: &mut Ui, label: &str, ready: bool) -> Outcome {
    let text = RichText::new(label).color(theme::on_accent());
    let rename = ui.add_enabled(ready, Button::new(text).fill(theme::accent()));
    let cancel = ui.button(t("button.cancel"));
    if rename.clicked() {
        return Outcome::Submit;
    }
    if cancel.clicked() {
        return Outcome::Cancel;
    }
    Outcome::Open
}

fn message(ui: &mut Ui, session: &Session) {
    if let Some(error) = session.error() {
        ui.colored_label(theme::error(), error.to_string());
        return;
    }
    let problems = session.counts().problems;
    if problems > 0 {
        let text = tn("bulk_rename.ui.problems", problems as u64, &[]);
        ui.colored_label(theme::error(), text);
    }
}
