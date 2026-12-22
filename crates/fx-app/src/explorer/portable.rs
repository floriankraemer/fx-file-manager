//! Phones and cameras: a tab on a `wpd://` location opens its device directly, with no saved server.

use super::Explorer;
use fx_core::{ServerId, portable};

impl Explorer {
    /// Attaches the device behind `server` unless it is attached, then lists the tab's folder.
    /// A device that was unplugged shows up as a lost connection when the listing fails.
    pub(super) fn load_portable_tab(&mut self, w: usize, index: usize, server: &ServerId) {
        let tab = &mut self.windows[w].tabs[index];
        let generation = tab.begin_load();
        let tab_id = tab.id();
        if self.remotes.connections.live(server).is_none() {
            match portable::open(server) {
                Ok(fs) => self.remotes.connections.attach(server, fs),
                Err(err) => {
                    self.windows[w].tabs[index].apply_load(generation, Err(err.to_string()));
                    return;
                }
            }
        }
        self.list_remote_tab(tab_id);
    }
}

#[cfg(test)]
mod tests {
    use crate::explorer::Explorer;
    use crate::explorer::tests::settle;
    use crate::servers::fixtures::{FakeFs, remote_at, sid};
    use crate::tab::LoadState;
    use fx_core::{Caps, LocalFs, Location, ProviderKind, RemoteLocation, portable};

    fn explorer() -> (tempfile::TempDir, Explorer) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("photo.jpg"), "x").unwrap();
        let mut ex = Explorer::new(dir.path().to_path_buf(), || {});
        settle(&mut ex);
        (dir, ex)
    }

    fn phone(dir: &tempfile::TempDir) -> Location {
        Location::Remote(RemoteLocation {
            kind: ProviderKind::Portable,
            path: LocalFs::remote_path(dir.path()).unwrap(),
            ..remote_at("phone", "/")
        })
    }

    #[test]
    fn a_device_that_cannot_be_opened_fails_the_tab() {
        let (dir, mut ex) = explorer();
        ex.navigate(phone(&dir));
        settle(&mut ex);
        let reason = portable::open(&sid("phone")).err().unwrap().to_string();
        let LoadState::Failed(text) = ex.active().state() else {
            panic!("expected a failure");
        };
        assert_eq!(*text, reason);
    }

    #[test]
    fn an_attached_device_is_listed() {
        let (dir, mut ex) = explorer();
        ex.remotes
            .connections
            .attach(&sid("phone"), FakeFs::new(Caps::LOCAL));
        ex.navigate(phone(&dir));
        settle(&mut ex);
        let LoadState::Loaded(view) = ex.active().state() else {
            panic!("not loaded: {:?}", ex.active().state());
        };
        assert_eq!(view.listing.entries.len(), 1);
    }
}
