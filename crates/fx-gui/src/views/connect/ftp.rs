//! The FTP / FTPS form.

use super::widgets::{TextField, check_row, hint, secret_hint, segmented, text_row};
use eframe::egui::Ui;
use fx_app::{FormDraft, FtpSecurity, t};

pub fn fields(ui: &mut Ui, draft: &mut FormDraft) {
    security(ui, draft);
    text_row(ui, &TextField::new(t("connect.host")), &mut draft.host);
    let default = draft
        .default_port()
        .map(|port| port.to_string())
        .unwrap_or_default();
    let port = TextField::new(t("connect.port"))
        .placeholder(&default)
        .narrow();
    text_row(ui, &port, &mut draft.port);
    login(ui, draft);
    let folder = TextField::new(t("connect.ftp.folder"));
    text_row(ui, &folder, &mut draft.root);
    hint(ui, t("connect.ftp.folder_hint"));
}

fn security(ui: &mut Ui, draft: &mut FormDraft) {
    let mut security = draft.ftp_security;
    let options = [
        (FtpSecurity::Explicit, t("connect.ftp.explicit")),
        (FtpSecurity::Implicit, t("connect.ftp.implicit")),
        (FtpSecurity::Plain, t("connect.ftp.plain")),
    ];
    if segmented(ui, t("connect.ftp.security"), &mut security, &options) {
        draft.set_ftp_security(security);
    }
}

fn login(ui: &mut Ui, draft: &mut FormDraft) {
    ui.add_enabled_ui(!draft.anonymous, |ui| {
        text_row(ui, &TextField::new(t("connect.user")), &mut draft.user);
    });
    check_row(ui, t("connect.anonymous"), &mut draft.anonymous);
    ui.add_enabled_ui(!draft.anonymous, |ui| {
        let password = TextField::new(t("connect.password")).password();
        text_row(ui, &password, &mut draft.password);
        secret_hint(ui, draft.editing.is_some());
    });
}
