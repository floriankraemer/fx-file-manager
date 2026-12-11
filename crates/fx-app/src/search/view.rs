//! State of one tab's recursive search: streamed hits, progress and how the run ended.

use fx_search::{FallbackReason, Hit, SearchProgress, SearchQuery, UnreadableFolder};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchStatus {
    Running,
    Complete,
    /// The user stopped the walk; the hits found so far stay.
    Stopped,
    /// More matches exist than the configured cap; delivery stopped at the cap.
    StoppedAtCap,
    /// The root could not be read.
    Failed(String),
}

/// The engine that answers a search, known once the worker has picked it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineUsed {
    pub id: &'static str,
    /// i18n key of the display name.
    pub name_key: &'static str,
    /// Reads the disk now rather than answering from an index.
    pub live: bool,
    /// When the index last caught up with the disk; `None` for live engines and indexes of unknown age.
    pub index_as_of: Option<SystemTime>,
    /// Set when the engine the user chose could not serve this folder and the walk answered instead.
    pub fallback: Option<FallbackReason>,
}

impl EngineUsed {
    /// Display name, followed by the age of the index for engines that answer from one.
    pub fn describe(&self, now: SystemTime) -> String {
        let name = crate::t(self.name_key);
        let Some(as_of) = self.index_as_of else {
            return name.to_owned();
        };
        let age = crate::format_age_long(now.duration_since(as_of).unwrap_or_default());
        crate::tr("search.index_info", &[("engine", name), ("age", &age)])
    }
}

/// What a search worker reports back.
pub(crate) enum SearchEvent {
    Engine(EngineUsed),
    Hits(Vec<Hit>),
    Unreadable(UnreadableFolder),
    /// Always the last event of a search; carries the hits the engine dropped because they no longer exist.
    Done(SearchStatus, u64),
}

/// Unreadable folders kept for listing; the count itself stays exact.
const MAX_LISTED_UNREADABLE: usize = 1_000;

#[derive(Debug)]
pub struct SearchView {
    root: PathBuf,
    text: String,
    query: SearchQuery,
    hits: Vec<Hit>,
    unreadable: Vec<UnreadableFolder>,
    status: SearchStatus,
    started: Instant,
    elapsed: Option<Duration>,
    progress: Arc<SearchProgress>,
    selected: Option<usize>,
    engine: Option<EngineUsed>,
    dropped_stale: u64,
    live_forced: bool,
}

impl SearchView {
    pub(crate) fn new(root: PathBuf, text: String, query: SearchQuery) -> Self {
        Self {
            root,
            text,
            query,
            hits: Vec::new(),
            unreadable: Vec::new(),
            status: SearchStatus::Running,
            started: Instant::now(),
            elapsed: None,
            progress: Arc::default(),
            selected: None,
            engine: None,
            dropped_stale: 0,
            live_forced: false,
        }
    }

    /// Marks a search the user re-ran on the live walk against their engine settings.
    pub(crate) fn forced_live(mut self) -> Self {
        self.live_forced = true;
        self
    }

    pub(crate) fn progress(&self) -> Arc<SearchProgress> {
        Arc::clone(&self.progress)
    }

    /// The engine that answers; `None` until the worker has picked it.
    pub fn engine(&self) -> Option<&EngineUsed> {
        self.engine.as_ref()
    }

    /// Index hits that were dropped because the file is gone; known once the search has ended.
    pub fn dropped_stale(&self) -> u64 {
        self.dropped_stale
    }

    /// The user asked to search live instead of through the index.
    pub fn is_live_forced(&self) -> bool {
        self.live_forced
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn query(&self) -> &str {
        &self.text
    }

    /// The query contains `*` or `?` and is matched as a glob.
    pub fn is_glob(&self) -> bool {
        self.query.is_glob()
    }

    /// Byte range of the matched substring in `name`, for highlighting. `None` for globs.
    pub fn match_range(&self, name: &str) -> Option<Range<usize>> {
        self.query.match_range(name)
    }

    /// The walk found the searched folder on a network share; false until it has detected the storage.
    pub fn on_network(&self) -> bool {
        self.progress.on_network()
    }

    /// Matches in arrival order, unsorted.
    pub fn hits(&self) -> &[Hit] {
        &self.hits
    }

    /// Folder of `hit` relative to the search folder, `/`-separated with a trailing `/`; empty for the search folder itself.
    pub fn relative_folder(&self, hit: &Hit) -> String {
        let parent = hit.path.parent().unwrap_or(&self.root);
        let rel = parent.strip_prefix(&self.root).unwrap_or(parent);
        let text = rel
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        match text.is_empty() {
            true => text,
            false => text + "/",
        }
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Selects a hit; out-of-range rows clear the selection.
    pub fn select(&mut self, row: Option<usize>) {
        self.selected = row.filter(|&r| r < self.hits.len());
    }

    /// Moves the selection by `delta` rows, starting at the first or last hit when nothing is selected.
    pub fn move_selection(&mut self, delta: isize) {
        let Some(last) = self.hits.len().checked_sub(1) else {
            return;
        };
        let start = self
            .selected
            .map_or(if delta < 0 { last as isize + 1 } else { -1 }, |r| {
                r as isize
            });
        self.selected = Some((start + delta).clamp(0, last as isize) as usize);
    }

    pub fn matches(&self) -> usize {
        self.hits.len()
    }

    pub fn status(&self) -> &SearchStatus {
        &self.status
    }

    pub fn is_running(&self) -> bool {
        self.status == SearchStatus::Running
    }

    /// Folders walked: live while running, exact once the walk has ended, also when it was stopped.
    pub fn dirs_walked(&self) -> u64 {
        self.progress.scanned()
    }

    /// Number of folders that could not be read.
    pub fn unreadable(&self) -> u64 {
        self.progress.unreadable()
    }

    /// The first unreadable folders, at most 1,000; `unreadable()` counts them all.
    pub fn unreadable_folders(&self) -> &[UnreadableFolder] {
        &self.unreadable
    }

    /// Live while running, frozen when the search ends.
    pub fn elapsed(&self) -> Duration {
        self.elapsed.unwrap_or_else(|| self.started.elapsed())
    }

    /// Stops the walk and keeps the hits. No-op once the search has ended.
    pub(crate) fn cancel(&mut self) {
        self.progress.cancel();
        self.end(SearchStatus::Stopped);
    }

    /// Returns true if the view changed.
    pub(crate) fn apply(&mut self, event: SearchEvent) -> bool {
        match event {
            SearchEvent::Engine(engine) => {
                self.engine = Some(engine);
                true
            }
            SearchEvent::Hits(hits) => self.append(hits),
            SearchEvent::Unreadable(folder) => self.add_unreadable(folder),
            SearchEvent::Done(status, dropped) => {
                self.dropped_stale = dropped;
                self.end(status)
            }
        }
    }

    fn append(&mut self, hits: Vec<Hit>) -> bool {
        if !self.is_running() || hits.is_empty() {
            return false;
        }
        self.hits.extend(hits);
        true
    }

    fn add_unreadable(&mut self, folder: UnreadableFolder) -> bool {
        if !self.is_running() || self.unreadable.len() >= MAX_LISTED_UNREADABLE {
            return false;
        }
        self.unreadable.push(folder);
        true
    }

    /// The first ending wins: a stopped search keeps `Stopped` when the worker's `Done` arrives later.
    fn end(&mut self, status: SearchStatus) -> bool {
        if !self.is_running() {
            return false;
        }
        self.status = status;
        self.elapsed = Some(self.started.elapsed());
        true
    }
}

impl Drop for SearchView {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}
