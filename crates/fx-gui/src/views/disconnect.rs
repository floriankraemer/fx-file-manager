//! The confirmation before a disconnect that interrupts transfers or other tabs.

use super::modal::{button_row, default_focus, modal};
use crate::theme;
use eframe::egui::{Button, Context, ProgressBar, RichText, Ui};
use fx_app::{Explorer, ProviderKind, TransferImpact, t, tr};
use fx_core::ServerId;

/// Returns true when the dialog is done.
pub fn show(ctx: &Context, explorer: &mut Explorer, id: &ServerId) -> bool {
    let Some(name) = explorer.server(id).map(|profile| profile.name.clone()) else {
        return true;
    };
    let impact = explorer.disconnect_impact(id);
    let ssh = explorer.server(id).map(|p| p.kind()) == Some(ProviderKind::Sftp);
    modal(ctx, "disconnect-dialog", |ui| {
        ui.heading(tr("servers.disconnect.title", &[("name", &name)]));
        ui.add_space(6.0);
        ui.label(impact.summary());
        if impact.stops_transfers() {
            ui.colored_label(theme::dim(), t("servers.disconnect.stops_transfers"));
            ui.add_space(6.0);
        }
        for transfer in &impact.transfers {
            transfer_row(ui, transfer);
        }
        if ssh {
            ui.colored_label(theme::dim(), t("servers.disconnect.terminals_note"));
        }
        let mut done = false;
        button_row(ui, |ui| done = buttons(ui, explorer, id));
        done
    })
}

fn transfer_row(ui: &mut Ui, transfer: &TransferImpact) {
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.label(&transfer.label);
        ui.colored_label(theme::dim(), transfer.progress_text());
    });
    ui.add(ProgressBar::new(transfer.fraction()).desired_height(4.0));
}

fn buttons(ui: &mut Ui, explorer: &mut Explorer, id: &ServerId) -> bool {
    let confirm = ui.add(Button::new(
        RichText::new(t("servers.disconnect.confirm")).color(theme::error()),
    ));
    let cancel = ui.add(Button::new(t("button.cancel")));
    default_focus(ui, &cancel);
    if confirm.clicked() {
        explorer.disconnect_server(id);
    }
    confirm.clicked() || cancel.clicked()
}
