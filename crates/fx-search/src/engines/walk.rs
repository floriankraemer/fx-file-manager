//! The live parallel walk as a search engine.

use crate::engine::{
    Availability, Capabilities, SearchEngine, SearchError, SearchOutcome, SearchRequest,
};
use crate::hidden::{below_dot_dir, relative_prefix};
use crate::query::SearchQuery;
use crate::types::{Hit, SearchEvent, UnreadableFolder};
use fx_core::{
    Entry, ListError, Listing, WalkControl, WalkOptions, WalkVisitor, Walked, walk_cancellable,
};
use std::io;
use std::path::{Path, PathBuf};

/// Walks the tree live; never needs an index, so it is always ready.
pub struct WalkEngine;

impl SearchEngine for WalkEngine {
    fn id(&self) -> &'static str {
        "walk"
    }

    fn name_key(&self) -> &'static str {
        "search.engine.walk"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            live: true,
            relative_path_glob: true,
        }
    }

    fn availability(&self, _root: &Path) -> Availability {
        Availability::Ready { index_as_of: None }
    }

    fn search(
        &self,
        req: &SearchRequest<'_>,
        sink: &(dyn Fn(SearchEvent) + Sync),
    ) -> Result<SearchOutcome, SearchError> {
        let control = &req.progress.control;
        let walked = search(req.root, req.query, &WalkOptions::default(), control, sink)
            .map_err(|err: ListError| SearchError::Failed(err.to_string()))?;
        Ok(outcome(control, &walked))
    }
}

fn outcome(control: &WalkControl, walked: &Walked) -> SearchOutcome {
    SearchOutcome {
        scanned: control.dirs_read(),
        unreadable: control.unreadable(),
        index_as_of: None,
        dropped_stale: 0,
        on_network: walked.storage.is_networked(),
    }
}

/// Streams matches and unreadable folders below `root` to `on_event`, from many threads.
/// Cancelling `control` stops the walk; the returned stats then cover the part that was visited,
/// and `on_event` is not called after `search` returns.
pub fn search<F>(
    root: &Path,
    query: &SearchQuery,
    opts: &WalkOptions,
    control: &WalkControl,
    on_event: F,
) -> Result<Walked, ListError>
where
    F: Fn(SearchEvent) + Sync,
{
    let visitor = SearchVisitor {
        root,
        query,
        on_event,
    };
    walk_cancellable(root, opts, control, &visitor)
}

struct SearchVisitor<'a, F> {
    root: &'a Path,
    query: &'a SearchQuery,
    on_event: F,
}

impl<F: Fn(SearchEvent) + Sync> WalkVisitor for SearchVisitor<'_, F> {
    fn directory(&self, dir: &Path, listing: &Listing) {
        let mut batch = Batch::new(self.root, dir, listing);
        if self.query.matches_relative() {
            relative_hits(self.query, &mut batch);
        } else {
            name_hits(self.query, &mut batch);
        }
        if !batch.hits.is_empty() {
            (self.on_event)(SearchEvent::Hits(batch.hits));
        }
    }

    fn unreadable(&self, dir: &Path, err: &io::Error) {
        (self.on_event)(SearchEvent::Unreadable(UnreadableFolder {
            path: dir.to_path_buf(),
            error: err.to_string(),
        }));
    }
}

/// Hits of one directory. Allocates nothing until the first hit, and the dot-ancestor check
/// runs only for directories that have one.
struct Batch<'a> {
    root: &'a Path,
    dir: &'a Path,
    listing: &'a Listing,
    in_hidden_dir: Option<bool>,
    hits: Vec<Hit>,
}

impl<'a> Batch<'a> {
    fn new(root: &'a Path, dir: &'a Path, listing: &'a Listing) -> Self {
        Self {
            root,
            dir,
            listing,
            in_hidden_dir: None,
            hits: Vec::new(),
        }
    }

    fn push(&mut self, e: &Entry) {
        let in_hidden_dir = *self
            .in_hidden_dir
            .get_or_insert_with(|| below_dot_dir(self.root, self.dir));
        self.hits.push(Hit {
            path: child_path(self.dir, self.listing.name(e)),
            kind: e.kind,
            hidden: e.hidden || in_hidden_dir,
        });
    }
}

fn name_hits(query: &SearchQuery, batch: &mut Batch) {
    let listing = batch.listing;
    for e in &listing.entries {
        if query.matches_name(listing.name_bytes(e)) {
            batch.push(e);
        }
    }
}

fn relative_hits(query: &SearchQuery, batch: &mut Batch) {
    let listing = batch.listing;
    let mut haystack = relative_prefix(batch.root, batch.dir);
    let prefix_len = haystack.len();
    for e in &listing.entries {
        haystack.truncate(prefix_len);
        haystack.extend_from_slice(listing.name_bytes(e));
        if query.matches_name(&haystack) {
            batch.push(e);
        }
    }
}

/// Same path as `dir.join(name)` in a single allocation of the exact size.
fn child_path(dir: &Path, name: &std::ffi::OsStr) -> PathBuf {
    let mut path = PathBuf::with_capacity(dir.as_os_str().len() + 1 + name.len());
    path.push(dir);
    path.push(name);
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_path_equals_join() {
        let name = std::ffi::OsStr::new("f.txt");
        for dir in ["/r", "/r/", "/r/a b"] {
            let dir = Path::new(dir);
            assert_eq!(child_path(dir, name), dir.join(name));
        }
    }
}
