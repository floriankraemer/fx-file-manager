//! Bookmarked folders and their background availability checks.

use super::{Explorer, absolute};
use crate::location::is_browsable;
use crate::ops::NoticeKind;
use crate::probe::timed;
use crate::remote_paths::is_remote_path;
use crate::state::Bookmark;
use fx_core::Location;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

/// Result of the background folder check of one bookmark.
pub(super) struct BookmarkChecked {
    path: PathBuf,
    available: bool,
}

impl Explorer {
    pub fn bookmarks(&self) -> &[Bookmark] {
        &self.state.bookmarks
    }

    pub fn is_bookmarked(&self, path: &Path) -> bool {
        self.state
            .bookmarks
            .iter()
            .any(|b| b.path.as_local() == Some(path))
    }

    /// Bookmarks `path`, labelled with its folder name (the full path for a root). Already bookmarked is a no-op.
    /// The sidebar lists only folders on this computer, so a folder on a server is refused.
    pub fn add_bookmark(&mut self, path: PathBuf) {
        if self.refuse_remote_bookmark(&path) {
            return;
        }
        let path = absolute(path);
        if self.is_bookmarked(&path) {
            return;
        }
        let label = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        self.state.bookmarks.push(Bookmark {
            label,
            path: Location::Local(path.clone()),
        });
        self.save_state();
        self.spawn_bookmark_checks(vec![path]);
    }

    /// Out-of-range indices are ignored.
    pub fn remove_bookmark(&mut self, index: usize) {
        if index >= self.state.bookmarks.len() {
            return;
        }
        let removed = self.state.bookmarks.remove(index);
        if let Some(path) = removed.path.as_local() {
            self.availability.remove(path);
        }
        self.save_state();
    }

    /// The label is trimmed; an empty one is ignored.
    pub fn rename_bookmark(&mut self, index: usize, label: &str) {
        let label = label.trim();
        if label.is_empty() {
            return;
        }
        if let Some(bookmark) = self.state.bookmarks.get_mut(index) {
            bookmark.label = label.to_owned();
            self.save_state();
        }
    }

    /// Moves the bookmark at `from` so it ends up at index `to`. Out-of-range indices are ignored.
    pub fn move_bookmark(&mut self, from: usize, to: usize) {
        let len = self.state.bookmarks.len();
        if from >= len || to >= len || from == to {
            return;
        }
        let bookmark = self.state.bookmarks.remove(from);
        self.state.bookmarks.insert(to, bookmark);
        self.save_state();
    }

    /// Bookmarks the active tab's folder, or removes that bookmark if it exists.
    pub fn toggle_bookmark_active(&mut self) {
        self.toggle_bookmark(self.active().folder_path().to_path_buf());
    }

    /// Bookmarks `path`, or removes that bookmark if it exists.
    pub fn toggle_bookmark(&mut self, path: PathBuf) {
        if self.refuse_remote_bookmark(&path) {
            return;
        }
        let path = absolute(path);
        match self.state.bookmarks.iter().position(|b| b.path == path) {
            Some(index) => self.remove_bookmark(index),
            None => self.add_bookmark(path),
        }
    }

    fn refuse_remote_bookmark(&mut self, path: &Path) -> bool {
        let remote = is_remote_path(path);
        if remote {
            self.notify(NoticeKind::Error, crate::t("notice.bookmark_remote"));
        }
        remote
    }

    /// `None` until the background check of that bookmark's folder has finished.
    pub fn bookmark_available(&self, index: usize) -> Option<bool> {
        let bookmark = self.state.bookmarks.get(index)?;
        self.availability.get(bookmark.path.as_local()?).copied()
    }

    /// Re-checks every bookmarked folder on a worker thread (a dead network mount can block `stat` for seconds).
    /// Results arrive through [`Explorer::poll`]. Call on window focus so a remounted folder becomes usable.
    pub fn check_bookmarks(&mut self) {
        let paths = self
            .state
            .bookmarks
            .iter()
            .filter_map(|b| b.path.as_local().map(Path::to_path_buf))
            .collect();
        self.spawn_bookmark_checks(paths);
    }

    /// One short-lived thread per path, so a dead mount only stalls its own check.
    fn spawn_bookmark_checks(&mut self, paths: Vec<PathBuf>) {
        let limits = self.settings.archive.limits();
        for path in paths {
            if !self.bookmark_checking.insert(path.clone()) {
                log::debug!(
                    "bookmark check of {} still running, skipped",
                    path.display()
                );
                continue;
            }
            let tx = self.bookmark_tx.clone();
            let wake = Arc::clone(&self.wake);
            thread::spawn(move || {
                let check = || is_browsable(&path, limits);
                let available = timed("bookmark check", path.display(), check);
                let _ = tx.send(BookmarkChecked { path, available });
                wake();
            });
        }
    }

    /// Records finished bookmark checks. Returns true if any availability changed.
    pub(super) fn apply_bookmark_checks(&mut self) -> bool {
        let mut changed = false;
        while let Ok(checked) = self.bookmark_rx.try_recv() {
            self.bookmark_checking.remove(&checked.path);
            // Results for bookmarks removed meanwhile are dropped.
            if self.is_bookmarked(&checked.path) {
                changed |= self.availability.insert(checked.path, checked.available)
                    != Some(checked.available);
            }
        }
        changed
    }
}
