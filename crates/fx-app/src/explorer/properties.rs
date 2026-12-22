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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote_paths::path_of;
    use crate::servers::fixtures::remote_at;
    use fx_core::Location;

    fn explorer() -> (tempfile::TempDir, Explorer) {
        let dir = tempfile::tempdir().unwrap();
        let ex = Explorer::new(dir.path().to_path_buf(), || {});
        (dir, ex)
    }

    #[test]
    fn server_entries_have_no_properties_window() {
        let (_dir, mut ex) = explorer();
        let remote = path_of(&Location::Remote(remote_at("srv", "/a.txt")));
        assert!(ex.open_properties(vec![remote]).is_none());
        assert_eq!(
            ex.take_notice().unwrap().text,
            crate::t("notice.server_unsupported")
        );
    }

    #[test]
    fn system_commands_are_opt_in() {
        let (_dir, mut ex) = explorer();
        let none = Arc::clone(&ex.commands);
        ex.use_system_commands();
        assert!(!Arc::ptr_eq(&none, &ex.commands));
    }
}
