//! The WebDAV form: a Nextcloud / ownCloud preset that builds the address, or a full address.

use super::widgets::{TextField, check_row, hint, secret_hint, segmented, text_row, value_row};
use eframe::egui::Ui;
use fx_app::{FormDraft, WebDavPreset, t};

pub fn fields(ui: &mut Ui, draft: &mut FormDraft) {
    let options = [
        (WebDavPreset::Nextcloud, t("connect.dav.nextcloud")),
        (WebDavPreset::Generic, t("connect.dav.generic")),
    ];
    segmented(
        ui,
        t("connect.dav.service"),
        &mut draft.dav_preset,
        &options,
    );
    ui.add_space(4.0);
    match draft.dav_preset {
        WebDavPreset::Nextcloud => nextcloud(ui, draft),
        WebDavPreset::Generic => generic(ui, draft),
    }
}

fn nextcloud(ui: &mut Ui, draft: &mut FormDraft) {
    let installation =
        TextField::new(t("connect.dav.installation")).placeholder("https://cloud.example.com");
    text_row(ui, &installation, &mut draft.address);
    text_row(ui, &TextField::new(t("connect.user")), &mut draft.user);
    let password = TextField::new(t("connect.dav.app_password")).password();
    text_row(ui, &password, &mut draft.password);
    hint(ui, t("connect.dav.app_password_hint"));
    secret_hint(ui, draft.editing.is_some());
    let address = draft.generated_address().unwrap_or_default();
    value_row(ui, t("connect.dav.address"), &address);
    text_row(
        ui,
        &TextField::new(t("connect.dav.folder")),
        &mut draft.root,
    );
    hint(ui, t("connect.dav.folder_hint"));
}

fn generic(ui: &mut Ui, draft: &mut FormDraft) {
    let address = TextField::new(t("connect.dav.address")).placeholder("https://nas.local:5006/");
    text_row(ui, &address, &mut draft.address);
    hint(ui, t("connect.dav.address_hint"));
    ui.add_enabled_ui(!draft.anonymous, |ui| {
        text_row(ui, &TextField::new(t("connect.user")), &mut draft.user);
        let password = TextField::new(t("connect.password")).password();
        text_row(ui, &password, &mut draft.password);
        secret_hint(ui, draft.editing.is_some());
    });
    check_row(ui, t("connect.anonymous"), &mut draft.anonymous);
}
