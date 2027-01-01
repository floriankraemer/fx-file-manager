//! Fallback for external changes that no notification reports: periodic mtime checks of each window's
//! active folder and explicit revalidation.

use super::loading::dir_mtime;
use super::{Explorer, Window, WindowId};
use crate::tab::{LoadState, Tab};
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

#[cfg(test)]
impl StatChecked {
    pub(super) fn is_stale(&self, generation: u64) -> bool {
        self.stale && self.generation == generation
    }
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
        self.spawn_check(check);
    }

    pub(super) fn spawn_check(&self, check: StatCheck) {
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

/// What the worker thread needs to decide whether a tab's folder changed.
pub(super) struct StatCheck {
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
        if let LoadState::Loaded(view) = tab.state()
            && notified
            && DirWatcher::covers(view.storage)
        {
            return None;
        }
        Self::of_tab(window.id, tab)
    }

    pub(super) fn of_tab(window: WindowId, tab: &Tab) -> Option<Self> {
        let LoadState::Loaded(view) = tab.state() else {
            return None;
        };
        // Remote folders refresh only on request.
        tab.local_path()?;
        Some(Self {
            window,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer::loading::list_view;
    use crate::explorer::tests::{settle, wait_for};
    use fx_core::StorageKind;

    fn explorer() -> (tempfile::TempDir, Explorer) {
        let dir = tempfile::tempdir().unwrap();
        let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
        settle(&mut explorer);
        (dir, explorer)
    }

    fn report(explorer: &mut Explorer, generation: u64, stale: bool) {
        let checked = StatChecked {
            window: explorer.windows[0].id,
            tab_id: explorer.active().id(),
            generation,
            stale,
        };
        explorer.stat_tx.send(checked).unwrap();
        explorer.apply_stat_checks();
    }

    fn listed_at(explorer: &Explorer) -> SystemTime {
        match explorer.active().state() {
            LoadState::Loaded(view) => view.listed_at,
            _ => panic!("the folder is not listed"),
        }
    }

    #[test]
    fn an_unwatched_folder_is_checked_in_the_background_one_check_at_a_time() {
        let (dir, mut explorer) = explorer();
        let Ok(mut view) = list_view(dir.path().to_path_buf(), Default::default()) else {
            panic!("the folder cannot be listed");
        };
        view.storage = StorageKind::Network;
        view.mtime = Some(SystemTime::UNIX_EPOCH);
        let tab = &mut explorer.windows[0].tabs[0];
        let generation = tab.begin_load();
        tab.apply_load(generation, Ok(view));
        assert!(explorer.needs_idle_tick());
        let running = Some((explorer.active().id(), generation));
        let before = listed_at(&explorer);
        for _ in 0..2 {
            explorer.windows[0].next_tick = Instant::now();
            explorer.tick_revalidate(0);
            assert_eq!(explorer.windows[0].stat_in_flight, running);
        }
        wait_for(&mut explorer, "the new listing", |e| listed_at(e) != before);
    }

    #[test]
    fn a_stale_folder_is_listed_again() {
        let (_dir, mut explorer) = explorer();
        let (generation, before) = (explorer.active().generation(), listed_at(&explorer));
        report(&mut explorer, generation, true);
        let deadline = Instant::now() + Duration::from_secs(5);
        while listed_at(&explorer) == before {
            assert!(Instant::now() < deadline, "no new listing arrived");
            thread::sleep(Duration::from_millis(10));
            explorer.poll();
        }
    }

    #[test]
    fn an_answer_for_an_older_listing_changes_nothing() {
        let (_dir, mut explorer) = explorer();
        // A generation of its own, which the check after the start of the watch cannot answer for.
        let generation = explorer.windows[0].tabs[0].begin_load();
        let running = Some((explorer.active().id(), generation));
        explorer.windows[0].stat_in_flight = running;
        report(&mut explorer, generation - 1, true);
        assert_eq!(explorer.active().generation(), generation);
        assert_eq!(explorer.windows[0].stat_in_flight, running);
        report(&mut explorer, generation, false);
        assert_eq!(explorer.windows[0].stat_in_flight, None);
    }
}
