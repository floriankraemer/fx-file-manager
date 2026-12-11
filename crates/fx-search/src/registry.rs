//! Picks the engine that answers a search.

use crate::engine::{Availability, SearchEngine};
use crate::engines::walk::WalkEngine;
use std::path::Path;
use std::time::{Duration, SystemTime};

const WALK_ID: &str = "walk";

/// The `search.*` settings that steer engine choice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchConfig {
    pub use_indexes: bool,
    /// `"auto"` or an engine id.
    pub engine: String,
    pub max_index_age: Duration,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            use_indexes: true,
            engine: "auto".to_string(),
            max_index_age: Duration::from_secs(3600),
        }
    }
}

/// Why an explicitly chosen engine was replaced by the walk; shown to the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FallbackReason {
    UnknownEngine(String),
    NotCovered {
        engine: &'static str,
    },
    Unavailable {
        engine: &'static str,
        reason: String,
    },
}

pub struct Selection<'r> {
    pub engine: &'r dyn SearchEngine,
    pub fallback: Option<FallbackReason>,
    pub index_as_of: Option<SystemTime>,
}

/// The compiled-in engines in preference order, with the walk always last and always ready.
pub struct EngineRegistry {
    engines: Vec<Box<dyn SearchEngine>>,
    walk: WalkEngine,
}

impl Default for EngineRegistry {
    fn default() -> Self {
        Self::default_engines()
    }
}

impl EngineRegistry {
    /// The engines compiled for this OS, then the walk.
    pub fn default_engines() -> Self {
        Self::new(crate::engines::platform_engines())
    }

    /// `external` are the non-walk engines, best first.
    pub fn new(external: Vec<Box<dyn SearchEngine>>) -> Self {
        Self {
            engines: external,
            walk: WalkEngine,
        }
    }

    /// Every engine, the walk last.
    pub fn engines(&self) -> impl Iterator<Item = &dyn SearchEngine> {
        let external = self.engines.iter().map(|e| e.as_ref());
        external.chain(std::iter::once(&self.walk as &dyn SearchEngine))
    }

    /// May call `availability` (I/O), so run it on the worker thread.
    /// With `use_indexes` off no external engine is contacted.
    pub fn pick(&self, root: &Path, config: &SearchConfig) -> Selection<'_> {
        if !config.use_indexes || config.engine == WALK_ID {
            return self.walk_selection(None);
        }
        if config.engine == "auto" {
            return self.pick_auto(root, config.max_index_age);
        }
        self.pick_named(root, &config.engine)
    }

    fn walk_selection(&self, fallback: Option<FallbackReason>) -> Selection<'_> {
        Selection {
            engine: &self.walk,
            fallback,
            index_as_of: None,
        }
    }

    fn pick_auto(&self, root: &Path, max_age: Duration) -> Selection<'_> {
        let candidates = self.engines.iter().filter(|e| !e.capabilities().live);
        for engine in candidates {
            let Availability::Ready { index_as_of } = engine.availability(root) else {
                continue;
            };
            if is_fresh(index_as_of, max_age) {
                return Selection {
                    engine: engine.as_ref(),
                    fallback: None,
                    index_as_of,
                };
            }
        }
        self.walk_selection(None)
    }

    fn pick_named(&self, root: &Path, id: &str) -> Selection<'_> {
        let Some(engine) = self.engines.iter().find(|e| e.id() == id) else {
            return self.walk_selection(Some(FallbackReason::UnknownEngine(id.to_string())));
        };
        match engine.availability(root) {
            Availability::Ready { index_as_of } => Selection {
                engine: engine.as_ref(),
                fallback: None,
                index_as_of,
            },
            Availability::NotCovered => self.walk_selection(Some(FallbackReason::NotCovered {
                engine: engine.id(),
            })),
            Availability::Unavailable(reason) => {
                self.walk_selection(Some(FallbackReason::Unavailable {
                    engine: engine.id(),
                    reason,
                }))
            }
        }
    }
}

/// An index with no known age counts as live; one dated in the future counts as fresh.
fn is_fresh(index_as_of: Option<SystemTime>, max_age: Duration) -> bool {
    let Some(as_of) = index_as_of else {
        return true;
    };
    SystemTime::now()
        .duration_since(as_of)
        .map_or(true, |age| age <= max_age)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Capabilities, SearchError, SearchOutcome, SearchRequest};
    use crate::types::SearchEvent;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    struct Fake {
        id: &'static str,
        availability: Availability,
        probes: Arc<AtomicUsize>,
    }

    fn fake(id: &'static str, availability: Availability) -> Box<Fake> {
        Box::new(Fake {
            id,
            availability,
            probes: Arc::default(),
        })
    }

    impl SearchEngine for Fake {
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
            self.probes.fetch_add(1, Relaxed);
            self.availability.clone()
        }
        fn search(
            &self,
            _req: &SearchRequest<'_>,
            _sink: &(dyn Fn(SearchEvent) + Sync),
        ) -> Result<SearchOutcome, SearchError> {
            Ok(SearchOutcome::default())
        }
    }

    fn registry(a: Availability) -> EngineRegistry {
        EngineRegistry::new(vec![fake("idx", a)])
    }

    fn picked(registry: &EngineRegistry, engine: &str) -> (&'static str, Option<FallbackReason>) {
        let config = SearchConfig {
            engine: engine.to_string(),
            ..SearchConfig::default()
        };
        let s = registry.pick(Path::new("/"), &config);
        (s.engine.id(), s.fallback)
    }

    #[test]
    fn auto_uses_a_fresh_index_and_skips_stale_or_unready_ones() {
        let fresh = Availability::Ready {
            index_as_of: Some(SystemTime::now()),
        };
        assert_eq!(picked(&registry(fresh), "auto").0, "idx");
        let old = SystemTime::now() - Duration::from_secs(7200);
        let stale = Availability::Ready {
            index_as_of: Some(old),
        };
        assert_eq!(picked(&registry(stale), "auto").0, "walk");
        assert_eq!(
            picked(&registry(Availability::NotCovered), "auto").0,
            "walk"
        );
    }

    #[test]
    fn explicit_engine_that_cannot_serve_falls_back_with_a_reason() {
        let down = registry(Availability::Unavailable("off".into()));
        let (id, fallback) = picked(&down, "idx");
        assert_eq!(id, "walk");
        assert!(matches!(
            fallback,
            Some(FallbackReason::Unavailable { engine: "idx", .. })
        ));
        let (_, fallback) = picked(&registry(Availability::NotCovered), "idx");
        assert_eq!(fallback, Some(FallbackReason::NotCovered { engine: "idx" }));
        let (_, fallback) = picked(&down, "nope");
        assert_eq!(fallback, Some(FallbackReason::UnknownEngine("nope".into())));
    }

    #[test]
    fn indexes_off_contacts_no_engine() {
        let engine = fake("idx", Availability::Ready { index_as_of: None });
        let probes = Arc::clone(&engine.probes);
        let registry = EngineRegistry::new(vec![engine]);
        let config = SearchConfig {
            use_indexes: false,
            ..SearchConfig::default()
        };
        assert_eq!(registry.pick(Path::new("/"), &config).engine.id(), "walk");
        assert_eq!(probes.load(Relaxed), 0);
    }
}
