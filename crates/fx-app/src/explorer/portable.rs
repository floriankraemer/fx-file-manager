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
