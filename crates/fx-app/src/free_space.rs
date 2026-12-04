//! Free space of the sidebar drives: what is known, which drives are due for a new probe, and the workers that probe them.

use fx_core::{SpaceInfo, probe_free_space};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

/// A drive is probed at most this often; focus changes and finished transfers would otherwise probe in bursts.
pub(crate) const MIN_PROBE_INTERVAL: Duration = Duration::from_secs(5);

/// Decides which drives to probe: not twice within [`MIN_PROBE_INTERVAL`], and not while a probe of it is still running (a stalled device).
#[derive(Default)]
pub(crate) struct Throttle {
    last: HashMap<PathBuf, Instant>,
    running: HashSet<PathBuf>,
}

impl Throttle {
    /// The drives among `paths` that may be probed at `now`; they count as probing until [`Throttle::finish`].
    pub(crate) fn take_due(&mut self, paths: &[PathBuf], now: Instant) -> Vec<PathBuf> {
        let mut due = Vec::new();
        for path in paths {
            if self.is_due(path, now) {
                self.last.insert(path.clone(), now);
                self.running.insert(path.clone());
                due.push(path.clone());
            }
        }
        due
    }

    /// Forgets every probe, also those still running: their answers are dropped by the generation.
    pub(crate) fn reset(&mut self) {
        self.last.clear();
        self.running.clear();
    }

    pub(crate) fn finish(&mut self, path: &Path) {
        self.running.remove(path);
    }

    fn is_due(&self, path: &Path, now: Instant) -> bool {
        if self.running.contains(path) {
            return false;
        }
        self.last
            .get(path)
            .is_none_or(|at| now.saturating_duration_since(*at) >= MIN_PROBE_INTERVAL)
    }
}

/// The drives that contain one of `paths`, each at most once. A path inside a nested mount belongs to the deepest drive.
pub(crate) fn drives_holding(drives: &[PathBuf], paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for path in paths {
        let deepest = drives
            .iter()
            .filter(|d| path.starts_with(d))
            .max_by_key(|d| d.components().count());
        if let Some(drive) = deepest
            && !found.contains(drive)
        {
            found.push(drive.clone());
        }
    }
    found
}

struct Probed {
    generation: u64,
    drive: PathBuf,
    space: Option<SpaceInfo>,
}

pub(crate) struct FreeSpace {
    /// The sidebar's drives, as of the last places probe.
    drives: Vec<PathBuf>,
    known: HashMap<PathBuf, SpaceInfo>,
    throttle: Throttle,
    /// Bumped by [`FreeSpace::reset`]: probes started before it must not repopulate what was cleared.
    generation: u64,
    tx: Sender<Probed>,
    rx: Receiver<Probed>,
}

impl FreeSpace {
    pub(crate) fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            drives: Vec::new(),
            known: HashMap::new(),
            throttle: Throttle::default(),
            generation: 0,
            tx,
            rx,
        }
    }

    pub(crate) fn get(&self, drive: &Path) -> Option<SpaceInfo> {
        self.known.get(drive).copied()
    }

    pub(crate) fn drives(&self) -> &[PathBuf] {
        &self.drives
    }

    pub(crate) fn set_drives(&mut self, drives: Vec<PathBuf>) {
        self.known.retain(|path, _| drives.contains(path));
        self.drives = drives;
    }

    /// Forgets every measurement and drops the answers of probes still running.
    pub(crate) fn reset(&mut self) {
        self.known.clear();
        self.throttle.reset();
        self.generation += 1;
    }

    /// Starts one worker per drive of `drives` that is due. The answer arrives through [`FreeSpace::drain`].
    pub(crate) fn probe(&mut self, drives: &[PathBuf], wake: &Arc<dyn Fn() + Send + Sync>) {
        for drive in self.throttle.take_due(drives, Instant::now()) {
            let (tx, wake, generation) = (self.tx.clone(), Arc::clone(wake), self.generation);
            thread::spawn(move || {
                let space = probe_free_space(&drive);
                let _ = tx.send(Probed {
                    generation,
                    drive,
                    space,
                });
                wake();
            });
        }
    }

    /// Applies finished probes. Returns true if a measurement changed.
    pub(crate) fn drain(&mut self) -> bool {
        let mut changed = false;
        while let Ok(done) = self.rx.try_recv() {
            self.throttle.finish(&done.drive);
            if done.generation == self.generation {
                changed |= self.store(done.drive, done.space);
            }
        }
        changed
    }

    pub(crate) fn store(&mut self, drive: PathBuf, space: Option<SpaceInfo>) -> bool {
        let before = match space {
            Some(space) => self.known.insert(drive, space),
            None => self.known.remove(&drive),
        };
        before != space
    }
}
