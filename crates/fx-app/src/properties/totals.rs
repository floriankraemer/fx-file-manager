//! A snapshot of what the folder walk has counted so far.

use fx_core::meta::Tally;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Totals {
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    pub on_disk: u64,
    pub unreadable: u64,
    /// The walk is over, so the numbers are final.
    pub done: bool,
}

impl Totals {
    pub fn of(tally: &Tally, done: bool) -> Self {
        Self {
            files: tally.files.load(Relaxed),
            dirs: tally.dirs.load(Relaxed),
            bytes: tally.bytes.load(Relaxed),
            on_disk: tally.on_disk.load(Relaxed),
            unreadable: tally.unreadable.load(Relaxed),
            done,
        }
    }

    pub fn sum(all: &[Totals], done: bool) -> Self {
        let empty = Self {
            done,
            ..Self::default()
        };
        all.iter().fold(empty, |sum, t| Self {
            files: sum.files + t.files,
            dirs: sum.dirs + t.dirs,
            bytes: sum.bytes + t.bytes,
            on_disk: sum.on_disk + t.on_disk,
            unreadable: sum.unreadable + t.unreadable,
            ..sum
        })
    }
}
