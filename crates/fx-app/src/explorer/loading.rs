//! Background listing of tab folders. Results carry the tab's generation so stale ones are dropped.

use super::Explorer;
use super::servers::Intent;
use crate::tab::{LoadState, Tab};
use crate::view::DirView;
use fx_core::{ArchiveLimits, ListError, ListOptions, Location, list_dir, split_archive_path};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Instant, SystemTime};

pub(super) struct Completed {
    tab_id: u64,
    generation: u64,
    /// A background re-list of an already shown folder, as opposed to a navigation.
    revalidation: bool,
    result: Result<DirView, ListError>,
}

impl Explorer {
    /// Loads the tab's folder. A remote tab connects first if its server is not live.
    pub(super) fn start_load(&mut self, w: usize, index: usize) {
        self.load_tab(w, index, Intent::Navigate);
    }

    /// Like [`Explorer::start_load`] for loads nobody asked for, such as a refresh or a restored tab: they never connect.
    pub(super) fn start_passive_load(&mut self, w: usize, index: usize) {
        self.load_tab(w, index, Intent::Passive);
    }

    fn load_tab(&mut self, w: usize, index: usize, intent: Intent) {
        self.session_dirty = true;
        let Some(path) = self.windows[w].tabs[index]
            .local_path()
            .map(Path::to_path_buf)
        else {
            return self.load_remote_tab(w, index, intent);
        };
        let window = &mut self.windows[w];
        let tab = &mut window.tabs[index];
        tab.search_slot_mut().clear_if_moved(&path);
        let generation = tab.begin_load();
        let tab_id = tab.id();
        // Navigating cancels a running preload; the next completed load starts a new one.
        window.cancel_preload();
        if self.settings.preload_subfolders
            && let Some(view) = window.preloaded.remove(&path)
        {
            // Same generation as the fresh load below, which then replaces this possibly stale view.
            window.tabs[index].apply_load(generation, Ok(view));
            self.record_shown_visit(w, index);
        }
        self.spawn_load(tab_id, generation, path, false);
    }

    /// A folder painted from the preload counts as visited, even if left before its fresh listing arrives.
    fn record_shown_visit(&mut self, w: usize, index: usize) {
        if let Some(folder) = self.windows[w].tabs[index].take_visit(true) {
            self.record_recent(folder);
        }
    }

    /// Like [`Explorer::start_load`] for a folder the user asked for, which joins the recent folders once shown.
    pub(super) fn start_visit(&mut self, w: usize, index: usize) {
        self.windows[w].tabs[index].expect_visit();
        self.start_load(w, index);
    }

    pub(super) fn spawn_load(
        &self,
        tab_id: u64,
        generation: u64,
        path: PathBuf,
        revalidation: bool,
    ) {
        let tx = self.tx.clone();
        let wake = Arc::clone(&self.wake);
        let limits = self.settings.archive.limits();
        thread::spawn(move || {
            let started = Instant::now();
            let result = list_view(path.clone(), limits);
            log_listing(&path, &result, started);
            // A send only fails once the Explorer is gone, and then nobody needs the result.
            let _ = tx.send(Completed {
                tab_id,
                generation,
                revalidation,
                result,
            });
            wake();
        });
    }

    /// Applies finished loads to their tabs in any window, then preloads for windows whose active tab just loaded.
    /// Returns true if any tab changed.
    pub(super) fn apply_loads(&mut self) -> bool {
        let mut changed = false;
        let mut loaded = Vec::new();
        let mut again = Vec::new();
        while let Ok(done) = self.rx.try_recv() {
            if self.tab_load_finished(done.tab_id) {
                again.push(done.tab_id);
            }
            let Some(applied) = self.apply_completed(done) else {
                continue;
            };
            changed |= applied.changed;
            if let Some(folder) = applied.visited {
                self.record_recent(folder);
            }
            loaded.extend(applied.active_loaded);
        }
        for w in loaded {
            self.preload_unless_current(w);
        }
        for tab_id in again {
            self.relist_tab(tab_id);
        }
        changed
    }

    fn apply_completed(&mut self, done: Completed) -> Option<Applied> {
        let (w, window) = self
            .windows
            .iter_mut()
            .enumerate()
            .find(|(_, window)| window.tabs.iter().any(|tab| tab.id() == done.tab_id))?;
        let active_id = window.tabs[window.active].id();
        let tab = window.tabs.iter_mut().find(|tab| tab.id() == done.tab_id)?;
        if keeps_loaded_view(tab, &done) {
            return None;
        }
        let ok = done.result.is_ok();
        let changed = tab.apply_load(done.generation, done.result.map_err(|e| e.to_string()));
        let active_loaded = (changed && ok && tab.id() == active_id).then_some(w);
        let visited = changed.then(|| tab.take_visit(ok)).flatten();
        Some(Applied {
            changed,
            active_loaded,
            visited,
        })
    }

    /// A revalidation of the folder already being preloaded keeps that preload: cached views are
    /// only a first paint that a fresh load always replaces, so redoing up to PRELOAD_MAX listings
    /// on every focus change or mtime tick would buy nothing.
    fn preload_unless_current(&mut self, w: usize) {
        let window = &self.windows[w];
        if window.preload_parent.as_deref() != Some(window.tabs[window.active].path()) {
            self.maybe_preload(w);
        }
    }
}

fn log_listing(path: &Path, result: &Result<DirView, ListError>, started: Instant) {
    match result {
        Ok(view) => log::debug!(
            "listed {} ({} entries) in {:?}",
            path.display(),
            view.listing.entries.len(),
            started.elapsed()
        ),
        Err(err) => log::warn!("cannot list {}: {err}", path.display()),
    }
}

/// A transient error in a background revalidation must not replace a good listing with a failure page.
fn keeps_loaded_view(tab: &Tab, done: &Completed) -> bool {
    let Err(err) = &done.result else {
        return false;
    };
    let keep = done.revalidation
        && done.generation == tab.generation()
        && matches!(tab.state(), LoadState::Loaded(_));
    if keep {
        log::warn!(
            "revalidating {} failed, keeping the shown listing: {err}",
            tab.path().display()
        );
    }
    keep
}

/// Outcome of applying one finished load.
struct Applied {
    changed: bool,
    /// The window whose active tab just finished loading and may need a preload.
    active_loaded: Option<usize>,
    /// A folder the user asked for that is now shown.
    visited: Option<Location>,
}

/// Stats the folder before listing it, so a change made while listing leaves the recorded mtime older than the folder's.
pub(super) fn list_view(path: PathBuf, limits: ArchiveLimits) -> Result<DirView, ListError> {
    let listed_at = SystemTime::now();
    let mtime = dir_mtime(&path);
    let started = Instant::now();
    let archive = split_archive_path(&path).map(|(file, _)| file);
    list_dir(&path, &list_options(limits)).map(|listed| DirView {
        archive,
        ..DirView::new(path, listed, started.elapsed(), mtime, listed_at)
    })
}

/// A folder inside an archive changes when the archive file does.
pub(super) fn dir_mtime(path: &Path) -> Option<SystemTime> {
    modified(path).or_else(|| modified(&split_archive_path(path)?.0))
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

/// Listing is sorted by the view model, so the backend's own sort is skipped.
fn list_options(archive_limits: ArchiveLimits) -> ListOptions {
    ListOptions {
        sort: false,
        archive_limits,
        ..ListOptions::default()
    }
}
