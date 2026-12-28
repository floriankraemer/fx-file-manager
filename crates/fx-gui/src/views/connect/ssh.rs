//! The SSH / SFTP form.

use super::widgets::{TextField, hint, section, text_row};
use crate::views::controls::{Tone, notice};
use eframe::egui::Ui;
use fx_app::{FormDraft, t};

pub fn fields(ui: &mut Ui, draft: &mut FormDraft) {
    let host = TextField::new(t("connect.ssh.host")).placeholder(t("connect.ssh.host_placeholder"));
    text_row(ui, &host, &mut draft.host);
    hint(ui, t("connect.ssh.host_hint"));
    section(ui, "ssh-advanced", t("connect.advanced"), true, |ui| {
        advanced(ui, draft)
    });
}

fn advanced(ui: &mut Ui, draft: &mut FormDraft) {
    let default = draft
        .default_port()
        .map(|port| port.to_string())
        .unwrap_or_default();
    let port = TextField::new(t("connect.port"))
        .placeholder(&default)
        .narrow();
    text_row(ui, &port, &mut draft.port);
    hint(ui, t("connect.ssh.port_hint"));
    let folder = TextField::new(t("connect.starting_folder")).placeholder("~");
    text_row(ui, &folder, &mut draft.starting_folder);
    hint(ui, t("connect.ssh.folder_hint"));
}

pub fn note(ui: &mut Ui) {
    notice(ui, Tone::Info, t("connect.ssh.note"));
}
