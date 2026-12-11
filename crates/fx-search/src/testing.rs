//! A scriptable engine for tests of code that drives the registry.

use crate::engine::{
    Availability, Capabilities, SearchEngine, SearchError, SearchOutcome, SearchRequest,
};
use crate::types::{Hit, SearchEvent};
use fx_core::EntryKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::thread;
use std::time::Duration;

/// How often the engine was contacted.
#[derive(Debug, Default)]
pub struct Calls {
    pub availability: AtomicUsize,
    pub search: AtomicUsize,
}

impl Calls {
    pub fn total(&self) -> usize {
        self.availability.load(Relaxed) + self.search.load(Relaxed)
    }
}

/// An index-like engine: answers with `paths` one hit per batch, optionally slowly or failing midway.
pub struct FakeEngine {
    pub id: &'static str,
    pub availability: Availability,
    pub paths: Vec<PathBuf>,
    /// Reported as `SearchOutcome::dropped_stale`.
    pub stale: u64,
    pub batch_delay: Duration,
    /// Fails with `SearchError::Failed` after this many hits were sent.
    pub fail_after: Option<usize>,
    pub calls: Arc<Calls>,
}

impl FakeEngine {
    pub fn new(id: &'static str, availability: Availability, paths: Vec<PathBuf>) -> Self {
        Self {
            id,
            availability,
            paths,
            stale: 0,
            batch_delay: Duration::ZERO,
            fail_after: None,
            calls: Arc::default(),
        }
    }
}

impl SearchEngine for FakeEngine {
    fn id(&self) -> &'static str {
        self.id
    }

    fn name_key(&self) -> &'static str {
        "search.engine.fake"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            live: false,
            relative_path_glob: false,
        }
    }

    fn availability(&self, _root: &Path) -> Availability {
        self.calls.availability.fetch_add(1, Relaxed);
        self.availability.clone()
    }

    fn search(
        &self,
        req: &SearchRequest<'_>,
        sink: &(dyn Fn(SearchEvent) + Sync),
    ) -> Result<SearchOutcome, SearchError> {
        self.calls.search.fetch_add(1, Relaxed);
        for (sent, path) in self.paths.iter().enumerate() {
            if req.progress.is_cancelled() {
                break;
            }
            if self.fail_after == Some(sent) {
                return Err(SearchError::Failed("fake failure".to_owned()));
            }
            thread::sleep(self.batch_delay);
            let hit = Hit {
                path: path.clone(),
                kind: EntryKind::File,
                hidden: false,
            };
            sink(SearchEvent::Hits(vec![hit]));
        }
        let index_as_of = match &self.availability {
            Availability::Ready { index_as_of } => *index_as_of,
            _ => None,
        };
        Ok(SearchOutcome {
            index_as_of,
            dropped_stale: self.stale,
            ..SearchOutcome::default()
        })
    }
}
