//! View-model of one Properties window: reads the selection in the background, counts folders, applies changes.
//! Dropping it cancels the work; answers that belong to an older reading are ignored.

mod details;
mod general;
mod model;
mod multi;
mod permissions;
mod subject;
mod tabs;
mod totals;

pub use model::{Item, Tab, TabKind, Tri};

use crate::ops::{Job, NoticeKind, Outcome, display_name, validate_name};
use fx_core::WalkControl;
use fx_core::meta::{Tally, measure};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use subject::{Subject, Types};
use totals::Totals;

type Wake = Arc<dyn Fn() + Send + Sync>;

enum Message {
    Loaded(Vec<Subject>),
    Measured,
    Renamed { to: PathBuf, outcome: Outcome },
}

pub struct Properties {
    paths: Vec<PathBuf>,
    /// Bumped per reading of `paths`; messages of earlier readings are dropped.
    generation: u64,
    tx: Sender<(u64, Message)>,
    rx: Receiver<(u64, Message)>,
    wake: Wake,
    subjects: Option<Vec<Subject>>,
    /// One per path; only folders are counted.
    tallies: Vec<Arc<Tally>>,
    control: Arc<WalkControl>,
    measured: bool,
    /// The totals the tabs were built from.
    shown: Vec<Totals>,
    tabs: Vec<Tab>,
    name_draft: String,
    applying: bool,
    error: Option<String>,
    close_after_apply: bool,
    closing: bool,
    outcome: Option<Outcome>,
}

impl Properties {
    /// `None` for an empty selection. `wake` is called from worker threads when something arrived.
    pub(crate) fn open(paths: Vec<PathBuf>, wake: Wake) -> Option<Self> {
        if paths.is_empty() {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        let mut properties = Self {
            name_draft: display_name(&paths[0]),
            paths,
            generation: 0,
            tx,
            rx,
            wake,
            subjects: None,
            tallies: Vec::new(),
            control: Arc::default(),
            measured: false,
            shown: Vec::new(),
            tabs: Vec::new(),
            applying: false,
            error: None,
            close_after_apply: false,
            closing: false,
            outcome: None,
        };
        properties.load();
        Some(properties)
    }

    /// Starts reading `paths` again, cancelling the previous reading.
    fn load(&mut self) {
        self.control.cancel();
        self.generation += 1;
        self.control = Arc::default();
        self.tallies = self.paths.iter().map(|_| Arc::default()).collect();
        self.subjects = None;
        self.measured = false;
        let reading = Reading {
            paths: self.paths.clone(),
            tallies: self.tallies.clone(),
            control: Arc::clone(&self.control),
        };
        let (tx, wake, generation) = (self.tx.clone(), Arc::clone(&self.wake), self.generation);
        thread::spawn(move || {
            reading.run(|message| {
                // A closed window has dropped the receiver and wants no answer.
                let _ = tx.send((generation, message));
                wake();
            });
        });
    }

    /// Applies what the workers delivered. Returns true when something shown changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok((generation, message)) = self.rx.try_recv() {
            changed |= self.receive(generation, message);
        }
        let totals = self.totals();
        if self.subjects.is_some() && (changed || totals != self.shown) {
            self.rebuild(totals);
            changed = true;
        }
        changed
    }

    fn receive(&mut self, generation: u64, message: Message) -> bool {
        match message {
            Message::Renamed { to, outcome } => self.renamed(to, outcome),
            _ if generation != self.generation => return false,
            Message::Loaded(subjects) => self.subjects = Some(subjects),
            Message::Measured => self.measured = true,
        }
        true
    }

    fn totals(&self) -> Vec<Totals> {
        self.tallies
            .iter()
            .map(|tally| Totals::of(tally, self.measured))
            .collect()
    }

    fn rebuild(&mut self, totals: Vec<Totals>) {
        let subjects = self.subjects.as_deref().unwrap_or_default();
        self.tabs = tabs::build(subjects, &totals, self.measured);
        self.shown = totals;
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    /// Whether this window already shows exactly `paths`, in any order.
    pub fn shows(&self, paths: &[PathBuf]) -> bool {
        let sorted = |paths: &[PathBuf]| {
            let mut paths = paths.to_vec();
            paths.sort_unstable();
            paths
        };
        sorted(&self.paths) == sorted(paths)
    }

    pub fn title(&self) -> String {
        match self.paths.as_slice() {
            [only] => crate::tr("props.title", &[("name", &display_name(only))]),
            all => crate::tn("props.title_items", all.len() as u64, &[]),
        }
    }

    /// Empty until the entries are read.
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// True while reading, counting or applying: the totals move without a wake, so keep polling.
    pub fn busy(&self) -> bool {
        self.subjects.is_none() || !self.measured || self.applying
    }

    pub fn copy_all(&self) -> String {
        model::as_text(&self.title(), &self.tabs)
    }

    /// The text of the name field.
    pub fn name_draft(&mut self) -> &mut String {
        &mut self.name_draft
    }

    fn can_rename(&self) -> bool {
        self.tabs
            .iter()
            .flat_map(|tab| &tab.items)
            .any(|item| matches!(item, Item::Name { .. }))
    }

    /// The draft differs from the name on disk. A name that is not Unicode compares by its displayed form.
    fn renamed_draft(&self) -> bool {
        self.can_rename() && self.name_draft != display_name(&self.paths[0])
    }

    /// Why the typed name cannot be used.
    pub fn name_error(&self) -> Option<String> {
        if !self.renamed_draft() {
            return None;
        }
        validate_name(&self.name_draft).err().map(|e| e.to_string())
    }

    /// Why the last apply failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn can_apply(&self) -> bool {
        !self.applying && self.renamed_draft() && self.name_error().is_none()
    }

    /// Writes the changes in the background; nothing happens without a valid change.
    pub fn apply(&mut self) {
        if !self.can_apply() {
            return;
        }
        let from = self.paths[0].clone();
        let to = from
            .parent()
            .unwrap_or(Path::new(""))
            .join(&self.name_draft);
        self.applying = true;
        self.error = None;
        let (tx, wake, generation) = (self.tx.clone(), Arc::clone(&self.wake), self.generation);
        thread::spawn(move || {
            let job = Job::Rename {
                from,
                to: to.clone(),
            };
            let outcome = job.run();
            let _ = tx.send((generation, Message::Renamed { to, outcome }));
            wake();
        });
    }

    fn renamed(&mut self, to: PathBuf, outcome: Outcome) {
        self.applying = false;
        let close = std::mem::take(&mut self.close_after_apply);
        if outcome.notice.kind == NoticeKind::Error {
            self.error = Some(outcome.notice.text);
            return;
        }
        self.name_draft = display_name(&to);
        self.paths = vec![to];
        self.outcome = Some(outcome);
        self.closing = close;
        self.load();
    }

    /// The OK button: applies pending changes and closes once they succeeded.
    pub fn confirm(&mut self) {
        if self.applying {
            self.close_after_apply = true;
        } else if self.can_apply() {
            self.apply();
            self.close_after_apply = true;
        } else {
            // An unusable name keeps the window open so it can be corrected.
            self.closing = self.name_error().is_none();
        }
    }

    pub fn should_close(&self) -> bool {
        self.closing
    }

    /// What a successful apply changed on disk, once, for the file listings to follow.
    pub(crate) fn take_outcome(&mut self) -> Option<Outcome> {
        self.outcome.take()
    }
}

impl Drop for Properties {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

/// The worker's side of one load.
struct Reading {
    paths: Vec<PathBuf>,
    tallies: Vec<Arc<Tally>>,
    control: Arc<WalkControl>,
}

impl Reading {
    /// Delivers the entries first, then counts the folders into the shared tallies.
    fn run(&self, deliver: impl Fn(Message)) {
        let mut types = Types::system(crate::i18n::current());
        // ponytail: every entry probes its volume again; cache per device if huge selections feel slow.
        let subjects: Vec<Subject> = self
            .paths
            .iter()
            .take_while(|_| !self.control.is_cancelled())
            .map(|path| types.subject(path))
            .collect();
        if self.control.is_cancelled() {
            return;
        }
        let folders: Vec<bool> = subjects.iter().map(Subject::is_dir).collect();
        deliver(Message::Loaded(subjects));
        let work = self.paths.iter().zip(&self.tallies).zip(folders);
        for ((path, tally), _) in work.filter(|(_, is_dir)| *is_dir) {
            measure(path, tally, &self.control);
        }
        deliver(Message::Measured);
    }
}

#[cfg(test)]
mod tests;
