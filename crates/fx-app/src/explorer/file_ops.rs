//! Delete, rename and create-folder jobs, run one at a time in the background, and applying their outcomes.

use super::Explorer;
use crate::ops::{Job, NoticeKind, Outcome, unique_name, validate_name};
use crate::remote_ops;
use crate::remote_paths::{is_remote_path, location_of};
use crate::tab::LoadState;
use crate::undo::Direction;
use std::collections::{BTreeSet, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

impl Explorer {
    /// Deletes the entries at `rows` (indices into `active().order()`) in the background.
    /// `permanent = false` moves them to the OS trash; `true` removes them for good, never following symlinks.
    /// Out-of-range rows are ignored.
    pub fn delete(&mut self, rows: &[usize], permanent: bool) {
        let mut rows = rows.to_vec();
        rows.sort_unstable();
        rows.dedup();
        let paths: Vec<PathBuf> = rows
            .iter()
            .filter_map(|&row| self.entry_path(row))
            .collect();
        self.delete_paths(paths, permanent);
    }

    /// Like `delete`, for paths that are not rows of the active listing (e.g. folders in the tree).
    pub fn delete_paths(&mut self, paths: Vec<PathBuf>, permanent: bool) {
        if paths.is_empty() {
            return self.notify(NoticeKind::Error, crate::t("notice.nothing_to_delete"));
        }
        if paths.iter().any(|path| is_remote_path(path)) {
            return self.delete_remote(paths);
        }
        if self.refuse_read_only(!self.archive_parents(&paths).is_empty()) {
            return;
        }
        self.submit(Job::Delete { paths, permanent });
    }

    /// Renames the entry at `row` in place. The name must be a single valid component and must not exist yet.
    pub fn rename(&mut self, row: usize, new_name: &str) {
        let Some(from) = self.entry_path(row) else {
            return self.notify(NoticeKind::Error, crate::t("notice.rename_missing"));
        };
        self.rename_path(from, new_name);
    }

    /// Like `rename`, for a path that is not a row of the active listing (e.g. a folder in the tree).
    pub fn rename_path(&mut self, from: PathBuf, new_name: &str) {
        if let Err(err) = validate_name(new_name) {
            return self.notify(NoticeKind::Error, err.to_string());
        }
        if is_remote_path(&from) {
            return self.rename_remote(from, new_name);
        }
        if self.refuse_read_only(self.inside_archive(&from)) {
            return;
        }
        let Some(to) = from.parent().map(|dir| dir.join(new_name)) else {
            return self.notify(NoticeKind::Error, crate::t("notice.rename_impossible"));
        };
        self.submit(Job::Rename { from, to });
    }

    /// Renames many entries in one background job. Each pair is (from, to) in the same folder.
    /// Targets that are not sources must not exist; that is checked by the job right before it renames.
    pub fn bulk_rename(&mut self, renames: Vec<(PathBuf, PathBuf)>) {
        if renames.is_empty() {
            return;
        }
        if let Err(message) = self.check_bulk_rename(&renames) {
            return self.notify(NoticeKind::Error, message);
        }
        self.submit(Job::BulkRename { items: renames });
    }

    fn check_bulk_rename(&self, renames: &[(PathBuf, PathBuf)]) -> Result<(), String> {
        for (from, to) in renames {
            if is_remote_path(from) || from.parent() != to.parent() || from.parent().is_none() {
                return Err(crate::t("notice.rename_impossible").to_owned());
            }
            let name = to.file_name().unwrap_or_default().to_string_lossy();
            validate_name(&name).map_err(|err| err.to_string())?;
        }
        let parents: HashSet<&Path> = renames
            .iter()
            .filter_map(|(from, _)| from.parent())
            .collect();
        if parents.into_iter().any(|dir| self.is_archive_location(dir)) {
            return Err(crate::t("notice.archive_read_only").to_owned());
        }
        Ok(())
    }

    /// Creates a folder in the active tab's directory and selects it once the listing reloads.
    pub fn create_folder(&mut self, name: &str) {
        if let Err(err) = validate_name(name) {
            return self.notify(NoticeKind::Error, err.to_string());
        }
        if self.active().location().is_remote() {
            return self.create_folder_remote(name);
        }
        if self.refuse_read_only(self.is_archive_location(self.active().path())) {
            return;
        }
        let path = self.active().path().join(name);
        self.submit(Job::CreateFolder { path });
    }

    /// "New folder", or "New folder (2)" etc. if that name is taken in the active tab's listing.
    /// Reads the shown listing only, so it never touches the filesystem; a clash with an entry created
    /// since the last load is reported by the create job.
    pub fn suggest_folder_name(&self) -> String {
        let taken = self.listed_names();
        unique_name(crate::t("cmd.new_folder"), |name| {
            !taken.contains(&fold_case(name))
        })
    }

    /// Exact names of every entry of the shown listing, hidden ones included.
    pub fn listed_entry_names(&self) -> HashSet<OsString> {
        let LoadState::Loaded(view) = self.active().state() else {
            return HashSet::new();
        };
        let listing = &view.listing;
        listing
            .entries
            .iter()
            .map(|entry| listing.name(entry).to_owned())
            .collect()
    }

    fn listed_names(&self) -> HashSet<String> {
        let LoadState::Loaded(view) = self.active().state() else {
            return HashSet::new();
        };
        let listing = &view.listing;
        listing
            .entries
            .iter()
            .map(|entry| fold_case(&listing.name(entry).to_string_lossy()))
            .collect()
    }

    /// True while a file operation or transfer is running.
    pub fn busy(&self) -> bool {
        self.job_in_flight || self.transfers.active()
    }

    /// Takes back the latest undoable operation. Refused while a job or transfer runs.
    pub fn undo(&mut self) {
        self.replay(Direction::Undo);
    }

    /// Does again what the latest undo took back.
    pub fn redo(&mut self) {
        self.replay(Direction::Redo);
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// The operation undo would take back, e.g. "Rename a.txt to b.txt".
    pub fn undo_label(&self) -> Option<String> {
        self.history.undo_label()
    }

    /// The operation redo would do again.
    pub fn redo_label(&self) -> Option<String> {
        self.history.redo_label()
    }

    pub(super) fn replay(&mut self, direction: Direction) {
        if self.busy() {
            return self.notify(NoticeKind::Error, crate::t("notice.busy"));
        }
        if self.history.peek(direction).is_none() {
            let key = match direction {
                Direction::Undo => "undo.nothing_to_undo",
                Direction::Redo => "undo.nothing_to_redo",
            };
            return self.notify(NoticeKind::Info, crate::t(key));
        }
        if let Some(job) = self.replay_job(direction) {
            self.submit(job);
        }
    }

    /// The job that replays the next entry, or `None` (the entry stays) when the server it belongs to cannot take it.
    fn replay_job(&mut self, direction: Direction) -> Option<Job> {
        let server = self.history.peek(direction)?.server();
        let fs = match server {
            Some(server) => Some(self.replay_fs(&server, direction)?),
            None => None,
        };
        let entry = self.history.begin(direction)?;
        Some(match (fs, direction) {
            (Some(fs), _) => {
                Job::Remote(Box::new(move || remote_ops::replay(fs, entry, direction)))
            }
            (None, Direction::Undo) => Job::Undo(entry),
            (None, Direction::Redo) => Job::Redo(entry),
        })
    }

    pub(super) fn submit(&mut self, job: Job) {
        if self.job_in_flight {
            return self.notify(NoticeKind::Error, crate::t("notice.busy"));
        }
        self.job_in_flight = true;
        let tx = self.job_tx.clone();
        let wake = Arc::clone(&self.wake);
        thread::spawn(move || {
            let outcome = job.run();
            // As with loads: a failed send means the Explorer is gone and nobody needs the result.
            let _ = tx.send(outcome);
            wake();
        });
    }

    /// Applies finished jobs. Returns true if any finished.
    pub(super) fn apply_job_outcomes(&mut self) -> bool {
        let mut changed = false;
        while let Ok(mut outcome) = self.job_rx.try_recv() {
            self.job_in_flight = false;
            outcome.undo = self.history.settle(outcome.undo.take());
            let failure =
                (outcome.notice.kind == NoticeKind::Error).then(|| outcome.notice.text.clone());
            self.apply_outcome(outcome);
            self.after_job(failure);
            changed = true;
        }
        changed
    }

    /// Shows the notice and reloads every listing the operation touched, in all windows.
    pub(super) fn apply_outcome(&mut self, mut outcome: Outcome) {
        if let Some(entry) = outcome.undo.take() {
            self.history.record(entry);
        }
        self.drop_touched_preloads(&outcome);
        self.refresh_free_space_of(&outcome.touched);
        self.reload_touched_trees(&outcome);
        for w in 0..self.windows.len() {
            for index in 0..self.windows[w].tabs.len() {
                self.reload_tab_after(w, index, &outcome);
            }
        }
        self.push_notice(outcome.notice);
    }

    fn drop_touched_preloads(&mut self, outcome: &Outcome) {
        for window in &mut self.windows {
            window.cancel_preload();
            window
                .preloaded
                .retain(|cached, _| !outcome.touched.iter().any(|t| overlaps(t, cached)));
        }
    }

    /// One load per path is enough: the result fills every window's slot for it.
    fn reload_touched_trees(&mut self, outcome: &Outcome) {
        let loaded = outcome
            .touched
            .iter()
            .filter(|path| {
                self.windows
                    .iter()
                    .any(|w| w.tree.children.contains_key(*path))
            })
            .cloned()
            .collect();
        self.load_trees(loaded);
    }

    /// Moves tab `index` of window `w` out of a removed folder, or reloads it if the operation touched its folder.
    fn reload_tab_after(&mut self, w: usize, index: usize, outcome: &Outcome) {
        let tab = &mut self.windows[w].tabs[index];
        let path = tab.folder_path().to_path_buf();
        if let Some(parent) = surviving_parent(&path, &outcome.removed) {
            tab.navigate_to(location_of(&parent));
            return self.start_load(w, index);
        }
        if !outcome.touched.contains(&path) {
            return;
        }
        let names = names_to_select_in(outcome, &path);
        if !names.is_empty() {
            tab.select_names_after_load(names);
        }
        self.start_load(w, index);
    }
}

/// Windows and macOS volumes are usually case-insensitive, so "new folder" clashes with "New folder" there.
fn fold_case(name: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        name.to_lowercase()
    } else {
        name.to_owned()
    }
}

fn overlaps(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// Where a tab inside a removed folder goes: the parent of the outermost removed folder holding it.
/// Derived from the outcome alone, so no ancestor is probed on a possibly dead mount.
pub(super) fn surviving_parent(path: &Path, removed: &[PathBuf]) -> Option<PathBuf> {
    let outermost = removed
        .iter()
        .filter(|gone| path.starts_with(gone))
        .min_by_key(|gone| gone.components().count())?;
    Some(outermost.parent().unwrap_or(path).to_path_buf())
}

/// The names of the entries the operation created or renamed directly inside `dir`.
fn names_to_select_in(outcome: &Outcome, dir: &Path) -> BTreeSet<OsString> {
    outcome
        .created
        .iter()
        .chain(&outcome.selected)
        .filter(|path| path.parent() == Some(dir))
        .filter_map(|path| path.file_name().map(OsString::from))
        .collect()
}
