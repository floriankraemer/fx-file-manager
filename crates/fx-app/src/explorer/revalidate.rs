//! Fallback for external changes that no notification reports: periodic mtime checks of each window's
//! active folder and explicit revalidation.

use super::loading::dir_mtime;
use super::{Explorer, Window, WindowId};
use crate::tab::LoadState;
use crate::view::needs_relist;
use fx_core::DirWatcher;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

/// How often the open folder's mtime is checked for changes that no notification reported (see [`Explorer::poll`]).
pub const REVALIDATE_INTERVAL: Duration = Duration::from_secs(2);

/// Outcome of the background mtime check of a tab's folder.
pub(super) struct StatChecked {
    window: WindowId,
    tab_id: u64,
    generation: u64,
    stale: bool,
}

impl Explorer {
    /// Re-lists the active tab's folder without clearing the view, so there is no loading flash and the selection stays.
    /// The result arrives through [`Explorer::poll`]; navigating meanwhile discards it. Does nothing while the tab is loading.
    /// Change notifications (see `watch`) pick up external changes as they happen; call this on window focus
    /// to also cover file systems that do not deliver them.
    pub fn revalidate(&mut self) {
        let tab = self.active();
        if matches!(tab.state(), LoadState::Loading) || tab.location().is_remote() {
            return;
        }
        self.relist_tab(tab.id());
    }

    /// True while some window's folder gets no change notifications and so needs the idle tick to be polled.
    pub fn needs_idle_tick(&self) -> bool {
        let notified = self.watches.notified();
        self.windows
            .iter()
            .any(|w| StatCheck::of(w, notified).is_some())
    }

    /// Every `REVALIDATE_INTERVAL`, stats window `w`'s active folder on a worker thread and re-lists it if it changed.
    pub(super) fn tick_revalidate(&mut self, w: usize) {
        let notified = self.watches.notified();
        let window = &mut self.windows[w];
        let now = Instant::now();
        if now < window.next_tick {
            return;
        }
        window.next_tick = now + REVALIDATE_INTERVAL;
        let Some(check) = StatCheck::of(window, notified) else {
            return;
        };
        if window.stat_in_flight == Some(check.key()) {
            log::debug!(
                "mtime check of {} still running, skipped",
                check.path.display()
            );
            return;
        }
        window.stat_in_flight = Some(check.key());
        let tx = self.stat_tx.clone();
        let wake = Arc::clone(&self.wake);
        thread::spawn(move || {
            let checked = check.run();
            let stale = checked.stale;
            let _ = tx.send(checked);
            // Only a stale folder needs a repaint; otherwise the next idle tick clears the in-flight flag.
            if stale {
                wake();
            }
        });
    }

    /// Re-lists folders whose mtime check found them stale.
    pub(super) fn apply_stat_checks(&mut self) {
        while let Ok(checked) = self.stat_rx.try_recv() {
            if let Some(window) = self.windows.iter_mut().find(|w| w.id == checked.window)
                && window.stat_in_flight == Some((checked.tab_id, checked.generation))
            {
                window.stat_in_flight = None;
            }
            if checked.stale {
                self.relist_if_current(&checked);
            }
        }
    }

    /// A navigation or reload since the check bumped the generation and made it moot.
    fn relist_if_current(&mut self, checked: &StatChecked) {
        let current = self
            .windows
            .iter()
            .flat_map(|w| &w.tabs)
            .any(|tab| tab.id() == checked.tab_id && tab.generation() == checked.generation);
        if current {
            self.relist_tab(checked.tab_id);
        }
    }
}

/// What the worker thread needs to decide whether a window's active folder changed.
struct StatCheck {
    window: WindowId,
    tab_id: u64,
    generation: u64,
    path: PathBuf,
    mtime: Option<SystemTime>,
    listed_at: SystemTime,
}

impl StatCheck {
    fn of(window: &Window, notified: bool) -> Option<Self> {
        let tab = &window.tabs[window.active];
        let LoadState::Loaded(view) = tab.state() else {
            return None;
        };
        // Remote folders refresh only on request.
        tab.local_path()?;
        if notified && DirWatcher::covers(view.storage) {
            return None;
        }
        Some(Self {
            window: window.id,
            tab_id: tab.id(),
            generation: tab.generation(),
            path: tab.path().to_path_buf(),
            mtime: view.mtime,
            listed_at: view.listed_at,
        })
    }

    fn key(&self) -> (u64, u64) {
        (self.tab_id, self.generation)
    }

    fn run(self) -> StatChecked {
        StatChecked {
            window: self.window,
            tab_id: self.tab_id,
            generation: self.generation,
            stale: needs_relist(self.mtime, self.listed_at, dir_mtime(&self.path)),
        }
    }
}
