//! The "Connect to Server" dialog: connection types, a search over servers, and one form per type.

mod form;
mod ftp;
mod gdrive;
mod home;
mod kinds;
mod s3;
mod ssh;
mod webdav;
mod widgets;

use crate::views::modal::modal_sized;
use eframe::egui::{Context, Ui};
use form::Form;
use fx_app::{Explorer, FormDraft, ServerProfile};
use home::{Home, Pick};

pub use widgets::primary;

const WIDTH: f32 = 560.0;

pub enum Outcome {
    Open,
    Close,
    /// Windows connects SMB shares in the Connect network folder dialog, with this address if known.
    NetworkFolder(Option<String>),
}

enum Screen {
    Home(Home),
    Form(Box<Form>),
}

pub struct State {
    screen: Screen,
}

impl State {
    pub fn new() -> Self {
        Self {
            screen: Screen::Home(Home::new()),
        }
    }

    pub fn edit(profile: &ServerProfile) -> Self {
        Self::with_form(FormDraft::from_profile(profile))
    }

    fn with_form(draft: FormDraft) -> Self {
        Self {
            screen: Screen::Form(Box::new(Form::new(draft))),
        }
    }

    fn content(&mut self, ui: &mut Ui, explorer: &mut Explorer) -> Outcome {
        match &mut self.screen {
            Screen::Home(home) => {
                let pick = home::show(ui, explorer, home);
                self.follow(pick)
            }
            Screen::Form(form) => {
                let outcome = form::show(ui, explorer, form);
                self.follow_form(outcome)
            }
        }
    }

    fn follow(&mut self, pick: Pick) -> Outcome {
        match pick {
            Pick::Stay => Outcome::Open,
            Pick::Close => Outcome::Close,
            Pick::Form(draft) => {
                *self = Self::with_form(*draft);
                Outcome::Open
            }
            Pick::Network(address) => Outcome::NetworkFolder(address),
        }
    }

    fn follow_form(&mut self, outcome: form::Outcome) -> Outcome {
        match outcome {
            form::Outcome::Open => Outcome::Open,
            form::Outcome::Back => {
                *self = Self::new();
                Outcome::Open
            }
            form::Outcome::Close => Outcome::Close,
        }
    }

    /// Stops a sign-in that still waits for the browser; the dialog is going away.
    fn dismiss(&mut self, explorer: &Explorer) {
        if let Screen::Form(form) = &mut self.screen {
            form.abort(explorer);
        }
    }
}

/// Draws the dialog.
pub fn show(ctx: &Context, explorer: &mut Explorer, state: &mut State) -> Outcome {
    let mut outcome = Outcome::Open;
    let closed = modal_sized(ctx, "connect-dialog", WIDTH, |ui| {
        outcome = state.content(ui, explorer);
        !matches!(outcome, Outcome::Open)
    });
    if closed && matches!(outcome, Outcome::Open) {
        outcome = Outcome::Close;
    }
    if matches!(outcome, Outcome::Close) {
        state.dismiss(explorer);
    }
    outcome
}
