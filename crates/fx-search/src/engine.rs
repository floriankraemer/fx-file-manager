//! The interface every search engine implements, and the types that cross it.

use crate::query::SearchQuery;
use crate::types::SearchEvent;
use fx_core::WalkControl;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::SystemTime;

pub struct SearchRequest<'a> {
    pub root: &'a Path,
    pub query: &'a SearchQuery,
    /// Upper bound the engine may use to stop early; the app still enforces the cap.
    pub limit: usize,
    pub progress: &'a SearchProgress,
}

/// Cancel flag and live counters of one search, shared with the UI thread.
/// The walk reports through its `WalkControl`; index engines add to `scanned` and `unreadable`.
#[derive(Debug, Default)]
pub struct SearchProgress {
    pub control: WalkControl,
    pub scanned: AtomicU64,
    pub unreadable: AtomicU64,
}

impl SearchProgress {
    /// Stops the engine; it must return within 20 ms.
    pub fn cancel(&self) {
        self.control.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.control.is_cancelled()
    }

    /// Folders walked, or index records examined.
    pub fn scanned(&self) -> u64 {
        self.control.dirs_read() + self.scanned.load(Relaxed)
    }

    /// Folders that could not be read; always 0 for index engines.
    pub fn unreadable(&self) -> u64 {
        self.control.unreadable() + self.unreadable.load(Relaxed)
    }

    /// The root is on a network or remote volume; known once a walk has detected it.
    pub fn on_network(&self) -> bool {
        self.control.storage().is_some_and(|s| s.is_networked())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOutcome {
    pub scanned: u64,
    pub unreadable: u64,
    /// `None` for live engines; the time the index last caught up with the disk otherwise.
    pub index_as_of: Option<SystemTime>,
    /// Hits the engine returned that no longer exist on disk.
    pub dropped_stale: u64,
    pub on_network: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchError {
    /// The engine cannot run at all (not installed, service stopped, IPC refused).
    Unavailable(String),
    /// The engine runs but does not index the root.
    NotCovered,
    /// The search started and broke; hits already delivered stay valid.
    Failed(String),
}

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(why) | Self::Failed(why) => f.write_str(why),
            Self::NotCovered => f.write_str("the engine does not index this folder"),
        }
    }
}

impl std::error::Error for SearchError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    /// Reads the disk now (walk) rather than answering from an index.
    pub live: bool,
    /// Can match a glob against the path below the root natively.
    pub relative_path_glob: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    Ready { index_as_of: Option<SystemTime> },
    NotCovered,
    Unavailable(String),
}

/// Contract: hits lie below `req.root` and are never the root; every hit passes
/// `SearchQuery::matches` (see `HitFilter`); index hits are verified on disk.
pub trait SearchEngine: Send + Sync {
    /// Stable id used in settings and the CLI, e.g. "walk", "everything".
    fn id(&self) -> &'static str;
    /// i18n key of the display name.
    fn name_key(&self) -> &'static str;
    fn capabilities(&self) -> Capabilities;
    /// Cheap check, called on the worker thread before `search`; must not walk the tree.
    fn availability(&self, root: &Path) -> Availability;
    /// Streams events to `sink`, from any number of threads, until done or `req.progress` is
    /// cancelled. `sink` is not called after `search` returns.
    fn search(
        &self,
        req: &SearchRequest<'_>,
        sink: &(dyn Fn(SearchEvent) + Sync),
    ) -> Result<SearchOutcome, SearchError>;
}
