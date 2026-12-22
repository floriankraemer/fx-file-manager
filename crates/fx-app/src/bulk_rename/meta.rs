//! Reads the metadata a chain needs on worker threads and hands it to the UI in batches.

use super::{Meta, MetaCache, MetaNeeds, Stamp};
use crate::format::civil_from_days;
use fx_core::tags::{self, DateTime};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, thread};

const CHUNK: usize = 64;
const MAX_WORKERS: usize = 8;
const WAKE_INTERVAL: Duration = Duration::from_millis(50);
const SECS_PER_DAY: i64 = 86_400;

type Batch = Vec<(PathBuf, Meta)>;
type Wake = Arc<dyn Fn() + Send + Sync>;

/// Reads metadata for a list of paths in the background; results are merged by [`poll`](Self::poll).
/// Dropping the loader cancels the read.
pub struct MetaLoader {
    batches: Receiver<Batch>,
    cancel: Arc<AtomicBool>,
    total: usize,
    merged: usize,
}

impl MetaLoader {
    pub fn start(paths: Vec<PathBuf>, needs: MetaNeeds, wake: Wake) -> Self {
        let (tx, batches) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let total = paths.len();
        if needs.any() && total > 0 {
            let job = Job::new(paths, needs, tx, wake, cancel.clone());
            thread::spawn(move || job.run());
        }
        Self {
            batches,
            cancel,
            total,
            merged: if needs.any() { 0 } else { total },
        }
    }

    /// Merges the batches that arrived into `cache`; true when it added anything.
    pub fn poll(&mut self, cache: &mut MetaCache) -> bool {
        let before = self.merged;
        while let Ok(batch) = self.batches.try_recv() {
            self.merged += batch.len();
            cache.extend(batch);
        }
        self.merged != before
    }

    /// Paths merged so far and the number of paths.
    pub fn progress(&self) -> (usize, usize) {
        (self.merged, self.total)
    }

    pub fn finished(&self) -> bool {
        self.merged >= self.total
    }
}

impl Drop for MetaLoader {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}

struct Job {
    paths: Vec<PathBuf>,
    needs: MetaNeeds,
    next: AtomicUsize,
    tx: Mutex<Sender<Batch>>,
    wake: Wake,
    cancel: Arc<AtomicBool>,
    started: Instant,
    last_wake_ms: AtomicU64,
}

impl Job {
    fn new(
        paths: Vec<PathBuf>,
        needs: MetaNeeds,
        tx: Sender<Batch>,
        wake: Wake,
        cancel: Arc<AtomicBool>,
    ) -> Self {
        Self {
            paths,
            needs,
            next: AtomicUsize::new(0),
            tx: Mutex::new(tx),
            wake,
            cancel,
            started: Instant::now(),
            last_wake_ms: AtomicU64::new(0),
        }
    }

    fn run(self) {
        let workers = thread::available_parallelism().map_or(1, |n| n.get());
        let workers = workers
            .min(MAX_WORKERS)
            .min(self.paths.len().div_ceil(CHUNK));
        thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| self.work());
            }
        });
        (self.wake)();
    }

    fn work(&self) {
        let tx = self
            .tx
            .lock()
            .map_or_else(|p| p.into_inner().clone(), |tx| tx.clone());
        while !self.cancel.load(Relaxed) {
            let start = self.next.fetch_add(CHUNK, Relaxed);
            let Some(chunk) = self.paths.get(start..) else {
                return;
            };
            let batch = chunk
                .iter()
                .take(CHUNK)
                .map(|path| (path.clone(), read_meta(path, self.needs)))
                .collect();
            if tx.send(batch).is_err() {
                return;
            }
            self.wake_if_due();
        }
    }

    fn wake_if_due(&self) {
        let now = self.started.elapsed().as_millis() as u64;
        let last = self.last_wake_ms.load(Relaxed);
        let due = now.saturating_sub(last) >= WAKE_INTERVAL.as_millis() as u64;
        if due
            && self
                .last_wake_ms
                .compare_exchange(last, now, Relaxed, Relaxed)
                .is_ok()
        {
            (self.wake)();
        }
    }
}

fn read_meta(path: &Path, needs: MetaNeeds) -> Meta {
    let mut meta = Meta::default();
    if needs.dates {
        read_dates(path, &mut meta);
    }
    if needs.exif {
        read_exif(path, &mut meta);
    }
    if needs.id3 {
        read_id3(path, &mut meta);
    }
    meta
}

fn read_dates(path: &Path, meta: &mut Meta) {
    let Ok(stat) = fs::metadata(path) else { return };
    meta.modified = stat.modified().ok().map(stamp);
    meta.created = fx_core::creation_time(&stat).map(stamp);
}

fn read_exif(path: &Path, meta: &mut Meta) {
    let Ok(Some(exif)) = tags::read_exif(path) else {
        return;
    };
    meta.exif_date = exif.date_taken.map(exif_stamp);
    meta.camera = exif.camera;
}

fn read_id3(path: &Path, meta: &mut Meta) {
    let Ok(Some(id3)) = tags::read_id3(path) else {
        return;
    };
    meta.artist = id3.artist;
    meta.album = id3.album;
    meta.title = id3.title;
    meta.track = id3.track;
    meta.year = id3.year;
}

fn exif_stamp(date: DateTime) -> Stamp {
    Stamp {
        year: i32::from(date.year),
        month: date.month,
        day: date.day,
        hour: date.hour,
        minute: date.minute,
        second: date.second,
    }
}

/// UTC, like every other date the app shows (see `format::format_time`).
fn stamp(time: SystemTime) -> Stamp {
    let secs = match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64) - i64::from(e.duration().subsec_nanos() > 0),
    };
    let (year, month, day) = civil_from_days(secs.div_euclid(SECS_PER_DAY));
    let of_day = secs.rem_euclid(SECS_PER_DAY);
    Stamp {
        year: year as i32,
        month: month as u8,
        day: day as u8,
        hour: (of_day / 3600) as u8,
        minute: (of_day % 3600 / 60) as u8,
        second: (of_day % 60) as u8,
    }
}

#[cfg(test)]
mod edge_tests {
    use super::*;

    fn stamp_of(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Stamp {
        Stamp {
            year,
            month,
            day,
            hour,
            minute,
            second,
        }
    }

    #[test]
    fn an_exif_date_keeps_every_field() {
        let taken = DateTime {
            year: 2021,
            month: 3,
            day: 4,
            hour: 5,
            minute: 6,
            second: 7,
        };
        assert_eq!(exif_stamp(taken), stamp_of(2021, 3, 4, 5, 6, 7));
    }

    #[test]
    fn a_time_before_the_epoch_is_rounded_towards_the_past() {
        let half = UNIX_EPOCH - Duration::from_millis(500);
        assert_eq!(stamp(half), stamp_of(1969, 12, 31, 23, 59, 59));
        let day = UNIX_EPOCH - Duration::from_secs(86_400);
        assert_eq!(stamp(day), stamp_of(1969, 12, 31, 0, 0, 0));
    }

    #[test]
    fn a_read_nobody_listens_to_stops_after_the_first_batch() {
        let paths = vec![PathBuf::from("fx-missing"); 2 * CHUNK];
        let (tx, rx) = mpsc::channel();
        drop(rx);
        let needs = MetaNeeds {
            dates: true,
            exif: false,
            id3: false,
        };
        let job = Job::new(paths, needs, tx, Arc::new(|| {}), Arc::default());
        job.work();
        assert_eq!(job.next.load(Relaxed), CHUNK);
    }

    #[test]
    fn wakes_are_throttled() {
        let count = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&count);
        let wake: Wake = Arc::new(move || {
            counter.fetch_add(1, Relaxed);
        });
        let (tx, _rx) = mpsc::channel();
        let mut job = Job::new(Vec::new(), MetaNeeds::default(), tx, wake, Arc::default());
        job.wake_if_due();
        assert_eq!(count.load(Relaxed), 0, "too early");
        job.started = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .expect("the machine is up for a second");
        job.wake_if_due();
        assert_eq!(count.load(Relaxed), 1);
        // A wake that is still fresh, however slow the test machine is.
        job.last_wake_ms.store(u64::MAX, Relaxed);
        job.wake_if_due();
        assert_eq!(count.load(Relaxed), 1);
    }
}
