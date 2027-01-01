//! Native change notifications for open folders: inotify on Linux, ReadDirectoryChangesW on Windows,
//! FSEvents on macOS. Every folder is watched non-recursively, so only its own entries report.

use crate::StorageKind;
use notify::{Config, Event, EventKindMask, PathOp, RecommendedWatcher, Watcher};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

/// Watches a set of folders and reports which of them had entries added, removed, renamed or changed.
pub struct DirWatcher {
    tx: Sender<Vec<PathBuf>>,
    failed: Arc<AtomicBool>,
}

impl DirWatcher {
    /// `changed` runs on a notifier thread with the folder whose entries changed, or `None` when
    /// the OS dropped events and every watched folder may have changed.
    /// `started` runs on the worker thread for every folder added to the watched set, once its
    /// notifications are on: a change made before that is never reported.
    pub fn new(
        changed: impl Fn(Option<&Path>) + Send + 'static,
        started: impl Fn(&Path) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let failed = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&failed);
        let spawned = thread::Builder::new()
            .name("fx-watch".into())
            .spawn(move || run(&rx, changed, started, &flag));
        if let Err(err) = spawned {
            log::warn!("cannot start the folder watcher: {err}");
            failed.store(true, Ordering::Relaxed);
        }
        Self { tx, failed }
    }

    /// False once the OS refused to deliver notifications (no backend, watch limit reached);
    /// callers then poll instead.
    pub fn available(&self) -> bool {
        !self.failed.load(Ordering::Relaxed)
    }

    /// Whether folders on `storage` get change notifications; the others must be polled.
    pub fn covers(storage: StorageKind) -> bool {
        match storage {
            StorageKind::Network | StorageKind::Remote => false,
            // An open directory handle on Windows keeps a USB drive from being ejected.
            StorageKind::Removable => !cfg!(windows),
            _ => true,
        }
    }

    /// Replaces the watched folders. Returns at once: watches are added and removed on a worker
    /// thread, so a folder on a hung network mount cannot stall the caller.
    pub fn watch(&self, dirs: Vec<PathBuf>) {
        // Fails only when the worker could not start; the caller's mtime polling still covers changes.
        let _ = self.tx.send(dirs);
    }
}

fn run(
    rx: &Receiver<Vec<PathBuf>>,
    changed: impl Fn(Option<&Path>) + Send + 'static,
    started: impl Fn(&Path),
    failed: &AtomicBool,
) {
    let config = Config::default().with_event_kinds(EventKindMask::CORE);
    let mut watcher = match RecommendedWatcher::new(move |event| report(&event, &changed), config) {
        Ok(watcher) => watcher,
        Err(err) => {
            failed.store(true, Ordering::Relaxed);
            return log::warn!("folder change notifications unavailable: {err}");
        }
    };
    let mut watched = HashSet::new();
    while let Ok(mut dirs) = rx.recv() {
        dirs = newest(rx, dirs);
        let wanted: HashSet<PathBuf> = dirs.into_iter().filter(|d| watchable(d)).collect();
        apply(&mut watcher, diff(&watched, &wanted), failed);
        wanted.difference(&watched).for_each(|dir| started(dir));
        watched = wanted;
    }
}

/// Only the newest set matters; skips the ones queued while a slow watch call ran.
fn newest(rx: &Receiver<Vec<PathBuf>>, mut dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    while let Ok(newer) = rx.try_recv() {
        dirs = newer;
    }
    dirs
}

fn report(event: &notify::Result<Event>, changed: &impl Fn(Option<&Path>)) {
    let event = match event {
        Ok(event) => event,
        Err(err) => return log::debug!("folder watch error: {err}"),
    };
    if event.need_rescan() {
        return changed(None);
    }
    if event.kind.is_access() {
        return;
    }
    for parent in event.paths.iter().filter_map(|path| path.parent()) {
        changed(Some(parent));
    }
}

fn watchable(dir: &Path) -> bool {
    DirWatcher::covers(crate::sys::native::detect_storage(dir))
}

fn diff(watched: &HashSet<PathBuf>, wanted: &HashSet<PathBuf>) -> Vec<PathOp> {
    let gone = watched.difference(wanted).map(PathOp::unwatch);
    let new = wanted.difference(watched).map(PathOp::watch_non_recursive);
    gone.chain(new).collect()
}

/// Applies all `ops` in one batch (one FSEvents stream rebuild on macOS), skipping any that fail,
/// such as a folder deleted meanwhile.
fn apply(watcher: &mut RecommendedWatcher, mut ops: Vec<PathOp>, failed: &AtomicBool) {
    while !ops.is_empty() {
        let Err(err) = watcher.update_paths(ops) else {
            return;
        };
        if matches!(err.source.kind, notify::ErrorKind::MaxFilesWatch) {
            failed.store(true, Ordering::Relaxed);
        }
        let Some(op) = &err.origin else {
            return log::debug!("folder watch update failed: {}", err.source);
        };
        log::debug!("cannot watch {}: {}", op.as_path().display(), err.source);
        ops = err.remaining;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;

    const TIMEOUT: Duration = Duration::from_secs(10);

    fn watcher() -> (DirWatcher, Receiver<Option<PathBuf>>) {
        let (tx, rx) = mpsc::channel();
        let report = move |dir: Option<&Path>| {
            let _ = tx.send(dir.map(Path::to_path_buf));
        };
        (DirWatcher::new(report, |_| {}), rx)
    }

    /// Waits until `dir` reports, ignoring other folders; the watch starts asynchronously, so
    /// `touch` is repeated until the first notification arrives.
    fn wait_for(rx: &Receiver<Option<PathBuf>>, dir: &Path, touch: impl Fn(u32)) {
        for attempt in 0..(TIMEOUT.as_millis() / 100) as u32 {
            touch(attempt);
            if reported(rx, dir) {
                return;
            }
        }
        panic!("no change reported for {}", dir.display());
    }

    /// Whether `dir`, or every folder, reports within the next 100 ms.
    fn reported(rx: &Receiver<Option<PathBuf>>, dir: &Path) -> bool {
        std::iter::from_fn(|| rx.recv_timeout(Duration::from_millis(100)).ok())
            .any(|got| got.as_deref().is_none_or(|got| same_dir(got, dir)))
    }

    /// macOS reports temp folders under /private/var while tempfile hands out /var.
    fn same_dir(a: &Path, b: &Path) -> bool {
        a == b || fs::canonicalize(a).ok() == fs::canonicalize(b).ok()
    }

    #[test]
    fn network_and_remote_folders_are_not_covered() {
        assert!(!DirWatcher::covers(StorageKind::Network));
        assert!(!DirWatcher::covers(StorageKind::Remote));
        assert!(DirWatcher::covers(StorageKind::Ssd));
    }

    #[test]
    fn reports_created_and_removed_entries() {
        let dir = tempfile::tempdir().unwrap();
        let (watcher, rx) = watcher();
        watcher.watch(vec![dir.path().to_path_buf()]);
        wait_for(&rx, dir.path(), |n| {
            fs::write(dir.path().join(format!("{n}.txt")), b"x").unwrap();
        });
        fs::create_dir(dir.path().join("sub")).unwrap();
        wait_for(&rx, dir.path(), |_| {});
    }

    #[test]
    fn every_change_after_the_start_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let (started_tx, started_rx) = mpsc::channel();
        let watcher = DirWatcher::new(
            move |dir| {
                let _ = tx.send(dir.map(Path::to_path_buf));
            },
            move |dir| {
                let _ = started_tx.send(dir.to_path_buf());
            },
        );
        watcher.watch(vec![dir.path().to_path_buf()]);
        assert_eq!(started_rx.recv_timeout(TIMEOUT).unwrap(), dir.path());
        fs::write(dir.path().join("only.txt"), b"x").unwrap();
        wait_for(&rx, dir.path(), |_| {});
    }

    #[test]
    fn stops_reporting_unwatched_folders() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let (watcher, rx) = watcher();
        watcher.watch(vec![dir.path().to_path_buf()]);
        wait_for(&rx, dir.path(), |n| {
            fs::write(dir.path().join(format!("{n}.txt")), b"x").unwrap();
        });
        watcher.watch(vec![other.path().to_path_buf()]);
        wait_for(&rx, other.path(), |n| {
            fs::write(other.path().join(format!("{n}.txt")), b"x").unwrap();
        });
        while rx.try_recv().is_ok() {}
        fs::write(dir.path().join("late.txt"), b"x").unwrap();
        let late = rx.recv_timeout(Duration::from_millis(300));
        assert!(
            late.as_ref().map_or(true, |got| got
                .as_deref()
                .is_some_and(|got| !same_dir(got, dir.path()))),
            "unwatched folder still reported: {late:?}"
        );
    }

    #[test]
    fn only_the_newest_queued_set_is_watched() {
        let (tx, rx) = mpsc::channel();
        for set in ["b", "c"] {
            tx.send(vec![PathBuf::from(set)]).unwrap();
        }
        assert_eq!(newest(&rx, vec!["a".into()]), [PathBuf::from("c")]);
        assert_eq!(newest(&rx, vec!["a".into()]), [PathBuf::from("a")]);
    }

    #[test]
    fn the_worker_ends_with_its_handle() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let failed = AtomicBool::new(false);
        tx.send(vec![dir.path().to_path_buf()]).unwrap();
        drop(tx);
        run(&rx, |_| {}, |_| {}, &failed);
        assert!(!failed.load(Ordering::Relaxed));
    }

    #[test]
    fn events_report_the_parent_or_everything_after_a_drop() {
        use notify::event::{AccessKind, Flag};
        use notify::{Event, EventKind};

        let seen = std::cell::RefCell::new(Vec::new());
        let changed = |dir: Option<&Path>| seen.borrow_mut().push(dir.map(Path::to_path_buf));
        let file = PathBuf::from("/x/f");
        let access = Event::new(EventKind::Access(AccessKind::Read)).add_path(file.clone());
        report(&Ok(access), &changed);
        report(&Err(notify::Error::generic("lost")), &changed);
        report(&Ok(Event::new(EventKind::Any).add_path(file)), &changed);
        report(
            &Ok(Event::new(EventKind::Other).set_flag(Flag::Rescan)),
            &changed,
        );
        assert_eq!(*seen.borrow(), [Some(PathBuf::from("/x")), None]);
    }

    #[test]
    fn a_folder_that_cannot_be_watched_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let report_to = move |event: notify::Result<Event>| {
            report(&event, &|changed: Option<&Path>| {
                let _ = tx.send(changed.map(Path::to_path_buf));
            });
        };
        let mut watcher = RecommendedWatcher::new(report_to, Config::default()).unwrap();
        let failed = AtomicBool::new(false);
        let wanted = HashSet::from([dir.path().join("missing"), dir.path().to_path_buf()]);
        apply(&mut watcher, diff(&HashSet::new(), &wanted), &failed);
        wait_for(&rx, dir.path(), |n| {
            fs::write(dir.path().join(format!("{n}.txt")), b"x").unwrap();
        });
        assert!(!failed.load(Ordering::Relaxed));
    }

    #[test]
    fn a_missing_folder_does_not_block_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let (watcher, rx) = watcher();
        watcher.watch(vec![dir.path().join("missing"), dir.path().to_path_buf()]);
        wait_for(&rx, dir.path(), |n| {
            fs::write(dir.path().join(format!("{n}.txt")), b"x").unwrap();
        });
    }
}
