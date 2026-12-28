//! The "Connect network folder" dialog (Windows): the address of an SMB share and how to connect it.

use super::controls;
use super::modal::{button_row, modal, name_field};
use crate::theme;
use eframe::egui::{self, Context, Ui};
use egui_theme::widgets::Button;
use fx_app::{Explorer, t};
use fx_core::{NetworkFolder, ShareError, free_drive_letters, normalize_share};

pub struct State {
    address: String,
    /// Free letters, last first: Windows hands out Z: before Y:.
    letters: Vec<char>,
    drive: Option<char>,
    reconnect_at_sign_in: bool,
    other_credentials: bool,
    problem: Option<ShareError>,
    fresh: bool,
}

impl State {
    pub fn new() -> Self {
        let mut letters = free_drive_letters();
        letters.reverse();
        Self {
            address: String::new(),
            letters,
            drive: None,
            reconnect_at_sign_in: false,
            other_credentials: false,
            problem: None,
            fresh: true,
        }
    }

    /// A dialog with the address already filled in, e.g. from a pasted `smb://` URL.
    pub fn with_address(address: Option<String>) -> Self {
        Self {
            address: address.unwrap_or_default(),
            ..Self::new()
        }
    }

    /// Connects when the address is valid; otherwise remembers what is wrong with it. True when the dialog is done.
    fn submit(&mut self, explorer: &mut Explorer) -> bool {
        match normalize_share(&self.address) {
            Ok(share) => {
                explorer.connect_network_folder(NetworkFolder {
                    share,
                    drive: self.drive,
                    reconnect_at_sign_in: self.reconnect_at_sign_in,
                    other_credentials: self.other_credentials,
                });
                true
            }
            Err(problem) => {
                self.problem = Some(problem);
                false
            }
        }
    }
}

/// Draws the dialog. Returns true when it should be closed.
pub fn show(ctx: &Context, explorer: &mut Explorer, state: &mut State) -> bool {
    modal(ctx, "network-folder-dialog", |ui| {
        ui.heading(t("dialog.connect.title"));
        ui.add_space(6.0);
        let entered = address_field(ui, state);
        ui.add_space(6.0);
        options(ui, state);
        if let Some(problem) = &state.problem {
            ui.colored_label(theme::error(), t(problem_key(problem)));
        }
        ui.colored_label(theme::dim(), t("dialog.connect.note"));
        buttons(ui, explorer, state, entered)
    })
}

fn problem_key(problem: &ShareError) -> &'static str {
    match problem {
        ShareError::Empty => "dialog.connect.error_empty",
        ShareError::NotAShare => "dialog.connect.error_format",
        ShareError::MissingShare => "dialog.connect.error_share",
        ShareError::ControlCharacter => "dialog.connect.error_control",
    }
}

/// Returns true when Enter was pressed in the field.
fn address_field(ui: &mut Ui, state: &mut State) -> bool {
    let label = ui.label(t("dialog.connect.folder")).id;
    let entered = name_field(ui, &mut state.address, &mut state.fresh, None, label);
    ui.colored_label(theme::dim(), t("dialog.connect.folder_hint"));
    entered
}

fn options(ui: &mut Ui, state: &mut State) {
    egui::Grid::new("network-folder-options")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| drive_row(ui, state));
    controls::switch(
        ui,
        &mut state.reconnect_at_sign_in,
        t("dialog.connect.reconnect"),
    );
    controls::switch(
        ui,
        &mut state.other_credentials,
        t("dialog.connect.credentials"),
    );
}

fn drive_row(ui: &mut Ui, state: &mut State) {
    let label = ui.label(t("dialog.connect.drive"));
    let shown = state.drive.map_or_else(
        || t("dialog.connect.drive_none").to_owned(),
        |letter| format!("{letter}:"),
    );
    crate::views::controls::combo("network-folder-drive")
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut state.drive, None, t("dialog.connect.drive_none"));
            for letter in &state.letters {
                ui.selectable_value(&mut state.drive, Some(*letter), format!("{letter}:"));
            }
        })
        .response
        .labelled_by(label.id);
    ui.end_row();
}

fn buttons(ui: &mut Ui, explorer: &mut Explorer, state: &mut State, entered: bool) -> bool {
    let mut close = false;
    button_row(ui, |ui| {
        let connect = ui.add(controls::primary(t("button.connect")));
        let cancel = ui.add(Button::new(t("button.cancel")));
        close = (connect.clicked() || entered) && state.submit(explorer);
        close |= cancel.clicked();
    });
    close
}
