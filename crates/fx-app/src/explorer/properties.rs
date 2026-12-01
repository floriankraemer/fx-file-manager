//! Opening Properties windows and following the changes they make.

use super::Explorer;
use crate::properties::Properties;
use std::path::PathBuf;
use std::sync::Arc;

impl Explorer {
    /// The view-model of a Properties window for `paths`. `None` for nothing, or for entries inside an archive.
    pub fn open_properties(&mut self, paths: Vec<PathBuf>) -> Option<Properties> {
        let archived = paths.iter().any(|path| self.inside_archive(path));
        if self.refuse_unavailable(archived) {
            return None;
        }
        Properties::open(paths, Arc::clone(&self.wake))
    }

    /// Polls `properties` and reloads the listings its changes touched. Returns true if it changed.
    pub fn settle_properties(&mut self, properties: &mut Properties) -> bool {
        let changed = properties.poll();
        if let Some(outcome) = properties.take_outcome() {
            self.apply_outcome(outcome);
        }
        changed
    }
}
