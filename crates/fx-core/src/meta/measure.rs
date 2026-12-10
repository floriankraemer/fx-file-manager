//! The totals of everything below a folder.

use crate::listing::{EntryKind, Listing};
use crate::walk::{WalkControl, WalkOptions, WalkVisitor, walk_cancellable};
use std::fmt::Display;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Enough to find the cause; `Tally::unreadable` still counts every one.
const FAILURES_KEPT: usize = 100;

/// A folder or entry that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub path: PathBuf,
    pub error: String,
}

/// Running totals, readable from another thread while [`measure`] adds to them.
#[derive(Debug, Default)]
pub struct Tally {
    /// Everything that is not a folder, symlinks included.
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    /// Content length of the regular files.
    pub bytes: AtomicU64,
    /// Allocated bytes of every entry; stays 0 where the platform does not report them.
    pub on_disk: AtomicU64,
    /// Folders that could not be read and entries that could not be stat'ed.
    pub unreadable: AtomicU64,
    failures: Mutex<Vec<Failure>>,
}

impl Tally {
    /// The first few that could not be read, oldest first.
    pub fn failures(&self) -> Vec<Failure> {
        self.failures
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    // The entry is listed before it is counted, so a reader that sees the count also finds the entry.
    fn fail(&self, path: &Path, err: &dyn Display) {
        let mut failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        if failures.len() < FAILURES_KEPT {
            failures.push(Failure {
                path: path.to_path_buf(),
                error: err.to_string(),
            });
        }
        drop(failures);
        self.unreadable.fetch_add(1, Relaxed);
    }
}

struct Visitor<'a> {
    tally: &'a Tally,
    control: &'a WalkControl,
}

impl Visitor<'_> {
    // ponytail: a file with several hard links counts once per name; dedupe by inode if totals must match `du`.
    fn add(&self, path: &Path, kind: EntryKind) {
        if kind == EntryKind::Dir {
            self.tally.dirs.fetch_add(1, Relaxed);
        } else {
            self.tally.files.fetch_add(1, Relaxed);
        }
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(err) => return self.tally.fail(path, &err),
        };
        if kind == EntryKind::File {
            self.tally.bytes.fetch_add(meta.len(), Relaxed);
        }
        let on_disk = super::size_on_disk(path, &meta).unwrap_or(0);
        self.tally.on_disk.fetch_add(on_disk, Relaxed);
    }
}

impl WalkVisitor for Visitor<'_> {
    fn directory(&self, dir: &Path, listing: &Listing) {
        for entry in &listing.entries {
            if self.control.is_cancelled() {
                return;
            }
            self.add(&dir.join(listing.name(entry)), entry.kind);
        }
    }

    fn unreadable(&self, dir: &Path, err: &io::Error) {
        self.tally.fail(dir, err);
    }
}

/// Adds what is below `root` (not `root` itself) to `tally`, never following symlinks.
/// Cancelling `control` stops it early and leaves partial totals.
pub fn measure(root: &Path, tally: &Tally, control: &WalkControl) {
    let visitor = Visitor { tally, control };
    if let Err(err) = walk_cancellable(root, &WalkOptions::default(), control, &visitor) {
        log::debug!("cannot measure {}: {err}", root.display());
        tally.fail(root, &err);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn totals(root: &Path, control: &WalkControl) -> [u64; 4] {
        let tally = Tally::default();
        measure(root, &tally, control);
        [&tally.files, &tally.dirs, &tally.bytes, &tally.unreadable].map(|c| c.load(Relaxed))
    }

    fn tree() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("a/b")).unwrap();
        fs::write(dir.path().join("a/one"), b"12345").unwrap();
        fs::write(dir.path().join("a/b/two"), b"123").unwrap();
        dir
    }

    #[test]
    fn counts_files_folders_and_bytes_below_the_root() {
        let dir = tree();
        assert_eq!(totals(dir.path(), &WalkControl::default()), [2, 2, 8, 0]);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_count_as_files_and_are_not_followed() {
        let dir = tree();
        let other = tree();
        std::os::unix::fs::symlink(other.path(), dir.path().join("link")).unwrap();
        assert_eq!(totals(dir.path(), &WalkControl::default()), [3, 2, 8, 0]);
    }

    #[cfg(unix)]
    #[test]
    fn allocated_bytes_are_summed() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("f"), vec![1u8; 10_000]).unwrap();
        let tally = Tally::default();
        measure(dir.path(), &tally, &WalkControl::default());
        let meta = fs::metadata(dir.path().join("f")).unwrap();
        assert_eq!(
            tally.on_disk.load(Relaxed),
            std::os::unix::fs::MetadataExt::blocks(&meta) * 512
        );
    }

    #[test]
    fn a_missing_root_is_one_unreadable_folder() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        assert_eq!(totals(&gone, &WalkControl::default()), [0, 0, 0, 1]);
    }

    #[cfg(unix)]
    #[test]
    fn a_locked_subfolder_is_reported_and_the_rest_counted() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tree();
        let locked = dir.path().join("a/b");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o0)).unwrap();
        let readable_anyway = fs::read_dir(&locked).is_ok();
        let got = totals(dir.path(), &WalkControl::default());
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        if !readable_anyway {
            assert_eq!(got, [1, 2, 5, 1]);
        }
    }

    #[test]
    fn a_cancelled_measure_counts_nothing() {
        let dir = tree();
        let control = WalkControl::default();
        control.cancel();
        assert_eq!(totals(dir.path(), &control), [0, 0, 0, 0]);
    }

    #[test]
    fn an_unreadable_folder_is_named_with_its_reason() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        let tally = Tally::default();
        measure(&gone, &tally, &WalkControl::default());
        let failures = tally.failures();
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, gone);
        assert!(!failures[0].error.is_empty());
    }

    #[test]
    fn only_the_first_failures_are_kept_but_all_are_counted() {
        let tally = Tally::default();
        let err = io::Error::from(io::ErrorKind::NotFound);
        for _ in 0..FAILURES_KEPT + 5 {
            tally.fail(Path::new("/x"), &err);
        }
        assert_eq!(tally.failures().len(), FAILURES_KEPT);
        assert_eq!(tally.unreadable.load(Relaxed), FAILURES_KEPT as u64 + 5);
    }

    #[test]
    fn an_entry_that_vanished_is_unreadable() {
        let tally = Tally::default();
        let control = WalkControl::default();
        let visitor = Visitor {
            tally: &tally,
            control: &control,
        };
        visitor.add(Path::new("/no/such/entry"), EntryKind::File);
        assert_eq!(tally.unreadable.load(Relaxed), 1);
        assert_eq!(tally.files.load(Relaxed), 1);
    }
}
