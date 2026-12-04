//! One connection form: the fields of a type, a status line and the buttons that test, save or connect.

use super::gdrive::{self, Click};
use super::widgets::{self, Tone, notice, primary, section, take_submit};
use super::{ftp, s3, webdav};
use super::{kinds, ssh};
use crate::theme;
use crate::views::icons::{self, Glyph};
use eframe::egui::{Align, Button, Label, Layout, RichText, ScrollArea, Sense, Ui, vec2};
use fx_app::{DraftError, DriveSignIn, Explorer, FormDraft, FormKind, TestResult, t, tr};
use std::time::Duration;

const ICON: f32 = 16.0;
/// Room the dialog needs besides its scrolling fields: padding, heading, status and buttons.
const CHROME: f32 = 200.0;

pub enum Outcome {
    Open,
    /// Back to the list of connection types.
    Back,
    Close,
}

/// A result that only holds while the form still says what it said when the result was made.
struct Snapshot<T> {
    draft: FormDraft,
    value: T,
}

enum Test {
    Idle,
    Running { token: u64, draft: FormDraft },
    Done(Snapshot<TestResult>),
}

struct Waiting {
    sign_in: DriveSignIn,
    cancelled: bool,
}

pub struct Form {
    draft: FormDraft,
    test: Test,
    problem: Option<Snapshot<DraftError>>,
    waiting: Option<Waiting>,
    sign_in_failed: Option<String>,
}

#[derive(Clone, Copy)]
enum Step {
    Test,
    Save,
    SaveAndConnect,
    Cancel,
    Remove,
    SignIn,
    CancelSignIn,
}

enum Status {
    Hint(&'static str),
    Running,
    Passed(Duration),
    Failed(String),
    Problem(DraftError),
}

impl Form {
    pub fn new(draft: FormDraft) -> Self {
        Self {
            draft,
            test: Test::Idle,
            problem: None,
            waiting: None,
            sign_in_failed: None,
        }
    }

    fn editing(&self) -> bool {
        self.draft.editing.is_some()
    }

    fn is_drive(&self) -> bool {
        self.draft.kind == FormKind::GoogleDrive
    }

    /// Ends a sign-in that is still waiting for the browser; for when the dialog is dismissed.
    pub fn abort(&mut self, explorer: &Explorer) {
        let Some(waiting) = self.waiting.take() else {
            return;
        };
        explorer.cancel_drive_sign_in(&waiting.sign_in.server);
    }

    fn poll(&mut self, explorer: &mut Explorer) -> Outcome {
        self.poll_test(explorer);
        self.poll_sign_in(explorer)
    }

    fn poll_test(&mut self, explorer: &mut Explorer) {
        let Test::Running { token, draft } = &self.test else {
            return;
        };
        let Some(value) = explorer.take_test_result(*token) else {
            return;
        };
        let draft = draft.clone();
        self.test = Test::Done(Snapshot { draft, value });
    }

    fn poll_sign_in(&mut self, explorer: &mut Explorer) -> Outcome {
        let Some(token) = self.waiting.as_ref().map(|w| w.sign_in.token) else {
            return Outcome::Open;
        };
        let Some(result) = explorer.take_drive_sign_in(token) else {
            return Outcome::Open;
        };
        let Some(waiting) = self.waiting.take() else {
            return Outcome::Open;
        };
        match result {
            Ok(email) => {
                let done =
                    explorer.finish_drive_sign_in(&self.draft, &waiting.sign_in.server, &email);
                self.finish(done)
            }
            Err(reason) => {
                self.sign_in_failed = (!waiting.cancelled).then_some(reason);
                Outcome::Open
            }
        }
    }

    fn finish(&mut self, result: Result<(), DraftError>) -> Outcome {
        let Err(error) = result else {
            return Outcome::Close;
        };
        self.remember_problem(error);
        Outcome::Open
    }

    fn remember_problem(&mut self, error: DraftError) {
        self.problem = Some(Snapshot {
            draft: self.draft.clone(),
            value: error,
        });
    }

    fn apply(&mut self, step: Step, explorer: &mut Explorer) -> Outcome {
        match step {
            Step::Test => self.start_test(explorer),
            Step::Save => {
                let saved = explorer.save_draft(&self.draft).map(drop);
                return self.finish(saved);
            }
            Step::SaveAndConnect => {
                let opened = explorer.save_and_open_draft(&self.draft);
                return self.finish(opened);
            }
            Step::Cancel => return Outcome::Close,
            Step::Remove => return self.remove(explorer),
            Step::SignIn => self.start_sign_in(explorer),
            Step::CancelSignIn => self.cancel_sign_in(explorer),
        }
        Outcome::Open
    }

    fn start_test(&mut self, explorer: &mut Explorer) {
        match explorer.test_draft(&self.draft) {
            Ok(token) => {
                let draft = self.draft.clone();
                self.test = Test::Running { token, draft };
            }
            Err(error) => self.remember_problem(error),
        }
    }

    fn start_sign_in(&mut self, explorer: &mut Explorer) {
        self.sign_in_failed = None;
        match explorer.start_drive_sign_in(&self.draft) {
            Ok(sign_in) => {
                self.waiting = Some(Waiting {
                    sign_in,
                    cancelled: false,
                });
            }
            Err(error) => self.remember_problem(error),
        }
    }

    fn cancel_sign_in(&mut self, explorer: &Explorer) {
        let Some(waiting) = self.waiting.as_mut() else {
            return;
        };
        waiting.cancelled = true;
        explorer.cancel_drive_sign_in(&waiting.sign_in.server);
    }

    fn remove(&mut self, explorer: &mut Explorer) -> Outcome {
        if let Some(id) = self.draft.editing.clone() {
            explorer.remove_saved_server(&id);
        }
        Outcome::Close
    }

    fn status(&self) -> Status {
        if let Some(problem) = self.problem.as_ref().filter(|p| p.draft == self.draft) {
            return Status::Problem(problem.value);
        }
        match &self.test {
            Test::Running { .. } => Status::Running,
            Test::Done(done) if done.draft == self.draft => match &done.value {
                Ok(elapsed) => Status::Passed(*elapsed),
                Err(reason) => Status::Failed(reason.clone()),
            },
            _ => Status::Hint(footer_hint(self.draft.kind)),
        }
    }
}

fn footer_hint(kind: FormKind) -> &'static str {
    match kind {
        FormKind::Ftp => t("connect.ftp.footer"),
        FormKind::WebDav => t("connect.dav.footer"),
        FormKind::S3 => t("connect.s3.footer"),
        FormKind::Ssh | FormKind::GoogleDrive => "",
    }
}

pub fn show(ui: &mut Ui, explorer: &mut Explorer, form: &mut Form) -> Outcome {
    let polled = form.poll(explorer);
    if !matches!(polled, Outcome::Open) {
        return polled;
    }
    if header(ui, form) {
        return Outcome::Back;
    }
    let drive_click = scrolling(ui, |ui| body(ui, form));
    let step = drive_click.or_else(|| footer(ui, form));
    let step = step.or_else(|| submit_step(ui, form));
    step.map_or(Outcome::Open, |step| form.apply(step, explorer))
}

/// Enter in a field does what the main button does.
/// The fields scroll when the window is too short for them; the buttons stay in view.
fn scrolling<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let room = (ui.ctx().content_rect().height() - CHROME).max(160.0);
    ScrollArea::vertical()
        .max_height(room)
        .auto_shrink([false, true])
        .show(ui, add)
        .inner
}

fn submit_step(ui: &Ui, form: &Form) -> Option<Step> {
    if !take_submit(ui.ctx()) {
        return None;
    }
    match (form.is_drive(), form.editing()) {
        (true, _) => None,
        (false, true) => Some(Step::Save),
        (false, false) => Some(Step::SaveAndConnect),
    }
}

/// Returns true when "back" was clicked.
fn header(ui: &mut Ui, form: &Form) -> bool {
    let back = !form.editing() && back_link(ui);
    let title = if let Some(id) = &form.draft.editing {
        let _ = id;
        tr(
            "connect.title_edit",
            &[("name", &form.draft.display_name())],
        )
    } else {
        tr(
            "connect.title_new",
            &[("kind", kinds::title(form.draft.kind))],
        )
    };
    ui.heading(title);
    ui.add_space(8.0);
    back
}

fn back_link(ui: &mut Ui) -> bool {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(ICON, ICON), Sense::hover());
        icons::glyph(ui, rect, Glyph::Back, theme::dim());
        let link =
            Button::new(RichText::new(t("connect.back")).color(theme::accent())).frame(false);
        ui.add(link).clicked()
    })
    .inner
}

fn body(ui: &mut Ui, form: &mut Form) -> Option<Step> {
    let editing = form.editing();
    let waiting = form.waiting.is_some();
    let failed = form.sign_in_failed.clone();
    let mut click = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = widgets::ROW_GAP;
        if editing {
            widgets::appearance(ui, &mut form.draft);
            ui.add_space(4.0);
        }
        match form.draft.kind {
            FormKind::GoogleDrive => {
                let view = gdrive::View {
                    waiting,
                    failed: failed.as_deref(),
                };
                click = gdrive::show(ui, &mut form.draft, &view);
            }
            _ => fields(ui, &mut form.draft),
        }
        for warning in form.draft.warnings() {
            notice(ui, Tone::Warning, t(warning.key()));
        }
        if !editing {
            section(
                ui,
                "connect-appearance",
                t("connect.appearance"),
                false,
                |ui| widgets::appearance(ui, &mut form.draft),
            );
        }
        if form.draft.kind == FormKind::Ssh {
            ssh::note(ui);
        }
    });
    click.map(|click| match click {
        Click::SignIn => Step::SignIn,
        Click::Cancel => Step::CancelSignIn,
    })
}

fn fields(ui: &mut Ui, draft: &mut FormDraft) {
    match draft.kind {
        FormKind::Ssh => ssh::fields(ui, draft),
        FormKind::Ftp => ftp::fields(ui, draft),
        FormKind::WebDav => webdav::fields(ui, draft),
        FormKind::S3 => s3::fields(ui, draft),
        FormKind::GoogleDrive => {}
    }
}

fn footer(ui: &mut Ui, form: &Form) -> Option<Step> {
    ui.add_space(8.0);
    let editing = form.editing();
    let status = form.status();
    if editing {
        show_status(ui, &status);
    }
    let mut step = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        step = buttons(ui, form);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if editing {
                step = step.or(remove_link(ui, form));
            } else {
                show_status(ui, &status);
            }
        });
    });
    step
}

/// Buttons in right-to-left order, the main action first.
fn buttons(ui: &mut Ui, form: &Form) -> Option<Step> {
    let mut step = None;
    let mut add = |ui: &mut Ui, button: Button<'_>, this: Step| {
        if ui.add(button).clicked() {
            step = Some(this);
        }
    };
    match (form.is_drive(), form.editing()) {
        (true, false) => add(ui, Button::new(t("button.cancel")), Step::Cancel),
        (true, true) | (false, true) => {
            add(ui, primary(t("button.save")), Step::Save);
            add(ui, Button::new(t("button.cancel")), Step::Cancel);
            if !form.is_drive() {
                add(ui, Button::new(t("connect.test")), Step::Test);
            }
        }
        (false, false) => {
            add(
                ui,
                primary(t("connect.save_and_connect")),
                Step::SaveAndConnect,
            );
            add(ui, Button::new(t("button.save")), Step::Save);
            add(ui, Button::new(t("connect.test")), Step::Test);
        }
    }
    step
}

fn remove_link(ui: &mut Ui, form: &Form) -> Option<Step> {
    let key = if form.is_drive() {
        "connect.remove_and_sign_out"
    } else {
        "connect.remove"
    };
    let link = Button::new(RichText::new(t(key)).color(theme::error())).frame(false);
    ui.add(link).clicked().then_some(Step::Remove)
}

fn show_status(ui: &mut Ui, status: &Status) {
    match status {
        Status::Hint("") => {}
        Status::Hint(text) => {
            ui.add(Label::new(RichText::new(*text).color(theme::dim())).truncate());
        }
        Status::Running => {
            ui.spinner();
            ui.label(RichText::new(t("connect.testing")).color(theme::dim()));
        }
        Status::Passed(elapsed) => passed(ui, *elapsed),
        Status::Failed(reason) => error_line(ui, reason),
        Status::Problem(error) => error_line(ui, t(error.key())),
    }
}

fn passed(ui: &mut Ui, elapsed: Duration) {
    let (rect, _) = ui.allocate_exact_size(vec2(ICON, ICON), Sense::hover());
    icons::glyph(ui, rect, Glyph::Check, theme::accent());
    let ms = elapsed.as_millis().to_string();
    ui.label(tr("connect.test_ok", &[("ms", &ms)]));
}

fn error_line(ui: &mut Ui, text: &str) {
    let label = Label::new(RichText::new(text).color(theme::error())).truncate();
    ui.add(label).on_hover_text(text);
}
