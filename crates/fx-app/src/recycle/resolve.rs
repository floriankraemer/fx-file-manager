use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::{TrashRef, Trashed};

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
