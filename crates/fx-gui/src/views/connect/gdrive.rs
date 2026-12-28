//! The Google Drive form: the user's own OAuth client, then a sign-in in the browser.

use super::widgets::{TextField, hint, text_row, value_row};
use crate::theme;
use crate::views::controls::{self, primary};
use crate::views::icons::{self, lucide};
use eframe::egui::{Align, Label, Layout, RichText, Sense, Ui, vec2};
use egui_theme::widgets::Button;
use fx_app::{FormDraft, t};

const DOCS: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/blob/master/docs/remote.md#google-drive"
);
const LOGO: f32 = 32.0;

pub enum Click {
    SignIn,
    Cancel,
}

/// What the form knows about a sign-in in progress.
pub struct View<'a> {
    pub waiting: bool,
    pub failed: Option<&'a str>,
}

pub fn show(ui: &mut Ui, draft: &mut FormDraft, view: &View<'_>) -> Option<Click> {
    let editing = draft.editing.is_some();
    ui.vertical_centered(|ui| {
        heading(ui);
        ui.add_space(4.0);
        client(ui, draft, editing);
        ui.add_space(4.0);
        ui.add(Label::new(RichText::new(t("connect.drive.privacy")).color(theme::dim())).wrap());
        ui.add_space(6.0);
        action(ui, view, editing)
    })
    .inner
}

fn heading(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(LOGO, LOGO), Sense::hover());
    icons::glyph(ui, rect, lucide::DRIVE, theme::accent());
    ui.label(RichText::new(t("connect.drive.heading")).heading());
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t("connect.drive.own_client")).color(theme::dim()));
        ui.hyperlink_to(t("connect.drive.how_to"), DOCS);
    });
}

fn client(ui: &mut Ui, draft: &mut FormDraft, editing: bool) {
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        if editing {
            value_row(ui, t("connect.drive.account"), &draft.account_email);
        }
        let id = TextField::new(t("connect.drive.client_id"))
            .placeholder("1234567890-abc.apps.googleusercontent.com");
        text_row(ui, &id, &mut draft.client_id);
        let secret = TextField::new(t("connect.drive.client_secret")).password();
        text_row(ui, &secret, &mut draft.client_secret);
        hint(ui, t("connect.drive.secret_hint"));
    });
}

fn action(ui: &mut Ui, view: &View<'_>, editing: bool) -> Option<Click> {
    let label = if editing {
        t("connect.drive.renew")
    } else {
        t("connect.drive.sign_in")
    };
    let sign_in = ui.add_enabled(!view.waiting, primary(label));
    if let Some(reason) = view.failed {
        ui.colored_label(theme::error(), reason);
    }
    let cancel = view.waiting && waiting_row(ui);
    if cancel {
        return Some(Click::Cancel);
    }
    sign_in.clicked().then_some(Click::SignIn)
}

/// Returns true when Cancel was clicked.
fn waiting_row(ui: &mut Ui) -> bool {
    ui.horizontal(|ui| {
        controls::busy(ui);
        ui.label(RichText::new(t("connect.drive.waiting")).color(theme::dim()));
        ui.add(Button::new(t("button.cancel"))).clicked()
    })
    .inner
}
