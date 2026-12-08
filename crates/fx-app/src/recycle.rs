//! The OS trash behind a trait, so that undo can be tested without touching the real one.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
mod os_limited;

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// One item in the trash and where it came from. `id` is whatever the backend needs to find it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TrashRef {
    pub(crate) original: PathBuf,
    pub(crate) id: OsString,
    pub(crate) deleted_at: i64,
}

/// What became of a path that was moved to the trash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Trashed {
    Found(TrashRef),
    /// Several trash items fit the path equally well, so none may be restored for it.
    Unreliable,
}

pub(crate) trait TrashBackend: Send + Sync {
    /// Moves each path to the trash. One result per path, in order.
    fn trash(&self, paths: &[PathBuf]) -> Vec<io::Result<Trashed>>;

    /// Puts each item back at its original path without replacing anything. One result per item, in order.
    fn restore(&self, items: &[TrashRef]) -> Vec<io::Result<()>>;
}

pub(crate) fn system() -> &'static dyn TrashBackend {
    #[cfg(target_os = "macos")]
    return &macos::System;
    #[cfg(not(target_os = "macos"))]
    return &os_limited::System;
}

#[cfg(test)]
pub(crate) mod fake;

struct Newest {
    item: TrashRef,
    ties: usize,
}

impl Newest {
    fn offer(&mut self, item: TrashRef) {
        match item.deleted_at.cmp(&self.item.deleted_at) {
            std::cmp::Ordering::Greater => *self = Self { item, ties: 1 },
            std::cmp::Ordering::Equal => self.ties += 1,
            std::cmp::Ordering::Less => {}
        }
    }
}

/// Finds, for each path, the trash item that holds it: the newest one deleted at or after `since` (unix seconds).
/// A path with several items from that same newest second is `Unreliable`, and so is one with none.
/// A single pass over `listing`, so a large trash stays cheap.
pub(crate) fn resolve(paths: &[PathBuf], listing: Vec<TrashRef>, since: i64) -> Vec<Trashed> {
    let wanted: HashSet<&Path> = paths.iter().map(PathBuf::as_path).collect();
    let mut newest: HashMap<PathBuf, Newest> = HashMap::new();
    let candidates = listing
        .into_iter()
        .filter(|item| item.deleted_at >= since && wanted.contains(item.original.as_path()));
    for item in candidates {
        match newest.get_mut(&item.original) {
            Some(known) => known.offer(item),
            None => {
                newest.insert(item.original.clone(), Newest { item, ties: 1 });
            }
        }
    }
    paths
        .iter()
        .map(|path| match newest.get(path) {
            Some(only) if only.ties == 1 => Trashed::Found(only.item.clone()),
            _ => Trashed::Unreliable,
        })
        .collect()
}
