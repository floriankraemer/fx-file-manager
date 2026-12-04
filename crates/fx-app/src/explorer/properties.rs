//! Opening Properties windows and following the changes they make.

use super::Explorer;
use crate::properties::Properties;
use crate::remote_paths::is_remote_path;
use fx_core::meta::share::SystemRunner;
use std::path::PathBuf;
use std::sync::Arc;

impl Explorer {
    /// The view-model of a Properties window for `paths`. `None` for nothing, or for entries inside an archive.
    pub fn open_properties(&mut self, paths: Vec<PathBuf>) -> Option<Properties> {
        if paths.iter().any(|path| is_remote_path(path)) {
            self.notify_error(crate::t("notice.server_unsupported"));
            return None;
        }
        let archived = paths.iter().any(|path| self.inside_archive(path));
        if self.refuse_unavailable(archived) {
            return None;
        }
        let properties = Properties::open(paths, Arc::clone(&self.wake))?;
        Some(properties.with_commands(Arc::clone(&self.commands)))
    }

    /// Lets the Properties windows run system commands; without this they find none.
    pub fn use_system_commands(&mut self) {
        self.commands = Arc::new(SystemRunner);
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
