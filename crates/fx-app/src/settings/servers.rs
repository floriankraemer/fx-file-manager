use serde::{Deserialize, Serialize};

/// What a tab of a remote folder is titled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabTitle {
    #[default]
    ServerFolder,
    Folder,
    Server,
}

/// Where opening a saved server starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReopenFolder {
    #[default]
    LastFolder,
    StartingFolder,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerSettings {
    pub tab_title: TabTitle,
    pub reopen: ReopenFolder,
    /// Offer `~/.ssh/config` hosts in the Connect dialog.
    pub show_ssh_config_hosts: bool,
    /// Reopen remote tabs of the last session, disconnected.
    pub restore_remote_tabs: bool,
    pub connect_timeout_secs: u64,
    /// Seconds between keep-alive probes of an idle connection; 0 turns them off.
    pub keepalive_secs: u64,
    /// Simultaneous file transfers per server.
    pub parallel_transfers: usize,
    pub remote_thumbnails: bool,
    /// Largest remote file the preview downloads.
    pub remote_preview_limit_mb: u64,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            tab_title: TabTitle::default(),
            reopen: ReopenFolder::default(),
            show_ssh_config_hosts: true,
            restore_remote_tabs: true,
            connect_timeout_secs: 15,
            keepalive_secs: 30,
            parallel_transfers: 4,
            remote_thumbnails: false,
            remote_preview_limit_mb: 20,
        }
    }
}

impl ServerSettings {
    pub(super) fn normalize(&mut self) {
        self.connect_timeout_secs = self.connect_timeout_secs.max(1);
        self.parallel_transfers = self.parallel_transfers.max(1);
    }
}
