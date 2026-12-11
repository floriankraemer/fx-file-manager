//! Which search engines are compiled in and what a background probe last found out about them.

use fx_search::{Availability, EngineRegistry};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineInfo {
    pub id: &'static str,
    /// i18n key of the display name.
    pub name_key: &'static str,
    /// Reads the disk now rather than answering from an index.
    pub live: bool,
    /// `None` until a probe has answered.
    pub availability: Option<Availability>,
}

impl EngineInfo {
    /// i18n key of what the last probe found; `None` while it is unknown.
    pub fn state_key(&self) -> Option<&'static str> {
        Some(match self.availability.as_ref()? {
            Availability::Ready { .. } => "search.engine_state.ready",
            Availability::NotCovered => "search.engine_state.not_covered",
            Availability::Unavailable(_) => "search.engine_state.unavailable",
        })
    }

    /// Why the engine cannot run, as the engine words it.
    pub fn unavailable_reason(&self) -> Option<&str> {
        match self.availability.as_ref()? {
            Availability::Unavailable(reason) => Some(reason),
            _ => None,
        }
    }
}

type Probed = Vec<(&'static str, Availability)>;

/// Probes run on a thread because `availability` may do I/O; the last answer is kept for the settings page.
pub(crate) struct EngineProbe {
    registry: Arc<EngineRegistry>,
    known: HashMap<&'static str, Availability>,
    probing: bool,
    tx: Sender<Probed>,
    rx: Receiver<Probed>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl EngineProbe {
    pub(crate) fn new(registry: Arc<EngineRegistry>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            registry,
            known: HashMap::new(),
            probing: false,
            tx,
            rx,
            wake,
        }
    }

    pub(crate) fn infos(&self) -> Vec<EngineInfo> {
        self.registry
            .engines()
            .map(|engine| EngineInfo {
                id: engine.id(),
                name_key: engine.name_key(),
                live: engine.capabilities().live,
                availability: self.known.get(engine.id()).cloned(),
            })
            .collect()
    }

    /// Starts a probe for `root` unless one is still running.
    pub(crate) fn refresh(&mut self, root: &Path) {
        if self.probing {
            return;
        }
        self.probing = true;
        let registry = Arc::clone(&self.registry);
        let (tx, wake, root) = (self.tx.clone(), Arc::clone(&self.wake), root.to_path_buf());
        thread::spawn(move || {
            let probed = registry
                .engines()
                .map(|engine| (engine.id(), engine.availability(&root)))
                .collect();
            // A send only fails once the Explorer is gone, and then nobody needs the answer.
            let _ = tx.send(probed);
            wake();
        });
    }

    /// Returns true if a probe answered.
    pub(crate) fn drain(&mut self) -> bool {
        let Ok(probed) = self.rx.try_recv() else {
            return false;
        };
        self.probing = false;
        self.known = probed.into_iter().collect();
        true
    }
}
