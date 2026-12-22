//! The rule every index engine applies to what its index returns, before anything reaches the sink.

use crate::hidden::{is_hidden, relative_bytes};
use crate::query::SearchQuery;
use crate::types::{Hit, SearchEvent};
use fx_core::EntryKind;
use std::fs::{self, FileType};
use std::path::Path;

/// Hits per sink call, so the UI keeps streaming when an index answers all at once.
pub const BATCH_SIZE: usize = 1024;

/// Checks candidate paths and forwards the survivors to the sink in batches: below the root and
/// not the root itself, matching the query, and still on disk (one `symlink_metadata` each).
pub struct HitFilter<'a> {
    root: &'a Path,
    query: &'a SearchQuery,
    sink: &'a (dyn Fn(SearchEvent) + Sync),
    batch: Vec<Hit>,
    dropped_stale: u64,
    accepted: usize,
}

impl<'a> HitFilter<'a> {
    pub fn new(
        root: &'a Path,
        query: &'a SearchQuery,
        sink: &'a (dyn Fn(SearchEvent) + Sync),
    ) -> Self {
        Self {
            root,
            query,
            sink,
            batch: Vec::new(),
            dropped_stale: 0,
            accepted: 0,
        }
    }

    pub fn push(&mut self, path: &Path) {
        let Some(relative) = relative_bytes(self.root, path) else {
            return;
        };
        let name = path.file_name().map_or(&[][..], |n| n.as_encoded_bytes());
        if !self.query.matches(name, &relative) {
            return;
        }
        let Ok(meta) = fs::symlink_metadata(path) else {
            self.dropped_stale += 1;
            return;
        };
        self.accepted += 1;
        self.batch.push(Hit {
            path: path.to_path_buf(),
            kind: kind_of(meta.file_type()),
            hidden: is_hidden(self.root, path, &meta),
        });
        if self.batch.len() >= BATCH_SIZE {
            self.flush();
        }
    }

    /// Hits accepted so far, for engines that stop at `SearchRequest::limit`.
    pub fn accepted(&self) -> usize {
        self.accepted
    }

    fn flush(&mut self) {
        if self.batch.is_empty() {
            return;
        }
        (self.sink)(SearchEvent::Hits(std::mem::take(&mut self.batch)));
    }

    /// Sends the last batch; returns how many hits were dropped because they are gone.
    pub fn finish(mut self) -> u64 {
        self.flush();
        self.dropped_stale
    }
}

fn kind_of(ty: FileType) -> EntryKind {
    if ty.is_symlink() {
        EntryKind::Symlink
    } else if ty.is_dir() {
        EntryKind::Dir
    } else if ty.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::SearchOptions;
    use std::sync::Mutex;

    #[test]
    fn keeps_matching_existing_hits_below_the_root_and_counts_ghosts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("a.txt"), b"x").unwrap();
        fs::write(root.join("b.rs"), b"x").unwrap();
        let query = SearchQuery::new("a.t", SearchOptions::default());
        let got = Mutex::new(Vec::new());
        let sink = |e| {
            if let SearchEvent::Hits(h) = e {
                got.lock().unwrap().extend(h);
            }
        };
        let mut filter = HitFilter::new(root, &query, &sink);
        for p in [
            root.join("a.txt"),
            root.join("b.rs"),
            root.join("gone-a.t"),
            root.to_path_buf(),
            Path::new("/elsewhere/a.t").to_path_buf(),
        ] {
            filter.push(&p);
        }
        assert_eq!(filter.finish(), 1);
        let got = got.into_inner().unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, root.join("a.txt"));
        assert_eq!(got[0].kind, EntryKind::File);
    }
}
