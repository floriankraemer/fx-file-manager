//! Saved servers, their connections, and listing remote folders in tabs.

use super::Explorer;
use crate::servers::{
    ConnectRow, ConnectionManager, ConnectionState, KeychainDialer, ServerBook, SignIns,
    connect_rows, read_ssh_config_hosts,
};
use crate::settings::{ReopenFolder, TabTitle};
use crate::tab::{LoadState, Tab};
use crate::view::DirView;
use fx_core::{
    Caps, FileSystem, FsError, Listed, Location, ProviderKind, RemoteLocation, RemotePath,
    ServerId, StorageKind, Strategy,
};
use fx_remote::{
    Secrets, ServerProfile, load_secrets, store_secrets_unless_blank, test_connection,
};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

/// A finished listing of a remote folder, not yet applied to its tab.
pub(super) struct RemoteListed {
    tab_id: u64,
    generation: u64,
    server: ServerId,
    /// The connection attempt that listed, see [`ConnectionManager::mark_lost`].
    attempt: u64,
    result: Result<DirView, FsError>,
}

/// How long a connection test took, or why it failed.
pub type TestResult = Result<Duration, String>;

/// Remote state of the explorer, kept apart from the local-folder fields.
pub(super) struct Remotes {
    pub(super) book: ServerBook,
    /// Where `servers.toml` is written; `None` disables persisting.
    pub(super) book_path: Option<std::path::PathBuf>,
    pub(super) connections: ConnectionManager,
    /// Servers connected without being saved; listed in the sidebar until they are disconnected.
    pub(super) session: Vec<ServerProfile>,
    listed_tx: Sender<RemoteListed>,
    listed_rx: Receiver<RemoteListed>,
    test_tx: Sender<(u64, TestResult)>,
    test_rx: Receiver<(u64, TestResult)>,
    tests: std::collections::HashMap<u64, TestResult>,
    next_test: u64,
    ssh_hosts: Option<Vec<String>>,
    pub(super) sign_ins: SignIns,
}

impl Remotes {
    pub(super) fn new(book: ServerBook, book_path: Option<std::path::PathBuf>) -> Self {
        let (listed_tx, listed_rx) = channel();
        let (test_tx, test_rx) = channel();
        Self {
            book,
            book_path,
            connections: ConnectionManager::new(Arc::new(KeychainDialer)),
            session: Vec::new(),
            listed_tx,
            listed_rx,
            test_tx,
            test_rx,
            tests: std::collections::HashMap::new(),
            next_test: 0,
            ssh_hosts: None,
            sign_ins: SignIns::new(),
        }
    }
}

/// Whether a load may open a connection. Only a navigation does; a refresh or a restored tab never does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Intent {
    Navigate,
    Passive,
}

impl Explorer {
    pub fn servers(&self) -> &[ServerProfile] {
        &self.remotes.book.servers
    }

    /// A saved server, or an unsaved one that is connected.
    pub fn server(&self, id: &ServerId) -> Option<&ServerProfile> {
        let unsaved = || self.remotes.session.iter().find(|p| p.id == *id);
        self.remotes.book.profile(id).or_else(unsaved)
    }

    pub fn recent_servers(&self) -> &[crate::servers::RecentServer] {
        &self.remotes.book.recent
    }

    /// An unused id for a new server called `name`.
    pub fn new_server_id(&self, name: &str) -> ServerId {
        self.remotes.book.unique_id(name)
    }

    /// Saves or replaces a profile. Non-blank `secrets` go to the keychain on a worker thread; blank ones keep the stored value.
    /// A connection that is up or being made reconnects when the profile or a secret changed.
    pub fn save_server(&mut self, profile: ServerProfile, secrets: Secrets) {
        let id = profile.id.clone();
        let changed = !secrets.is_blank() || self.remotes.book.profile(&id) != Some(&profile);
        self.store_secrets(id.clone(), secrets);
        self.remotes.book.upsert(profile);
        self.save_servers();
        if changed {
            self.restart_connection(&id);
        }
    }

    /// Drops the transfers and the connection of an edited server and dials it again with the new settings.
    fn restart_connection(&mut self, id: &ServerId) {
        if self.remotes.connections.state(id) == ConnectionState::Disconnected {
            return;
        }
        for transfer in self.transfers.on_server(id) {
            self.transfers.cancel(transfer);
        }
        self.reconnect_server(id);
    }

    /// Removes the profile, its keychain entries and recents, and disconnects it. Tabs on it keep their last listing.
    pub fn remove_server(&mut self, id: &ServerId) {
        let Some(profile) = self.detach_server(id) else {
            return;
        };
        thread::spawn(move || {
            if let Err(err) = fx_remote::delete_secrets(&profile) {
                log::warn!("cannot delete the secrets of {}: {err}", profile.id);
            }
        });
    }

    /// Disconnects and forgets the profile and its recents; deleting its keychain entries is up to the caller.
    pub(super) fn detach_server(&mut self, id: &ServerId) -> Option<ServerProfile> {
        self.remotes.connections.disconnect(id);
        self.remotes.connections.forget(id);
        let profile = self.remotes.book.remove(id)?;
        self.save_servers();
        Some(profile)
    }

    /// Starts a connection test on a worker thread and returns a token for [`Explorer::take_test_result`].
    /// Blank secrets fall back to the stored ones, so testing an edited server needs no re-entry.
    pub fn start_test_server(&mut self, profile: ServerProfile, secrets: Secrets) -> u64 {
        let token = self.remotes.next_test;
        self.remotes.next_test += 1;
        let (tx, wake) = (self.remotes.test_tx.clone(), Arc::clone(&self.wake));
        thread::spawn(move || {
            let _ = tx.send((token, run_test(&profile, &secrets)));
            wake();
        });
        token
    }

    pub fn take_test_result(&mut self, token: u64) -> Option<TestResult> {
        self.remotes.tests.remove(&token)
    }

    pub fn connect_server(&mut self, id: &ServerId) {
        let Some(profile) = self.server(id).cloned() else {
            return;
        };
        let timeout = Duration::from_secs(self.settings.servers.connect_timeout_secs);
        self.remotes
            .connections
            .begin_connect(&profile, timeout, &self.wake);
    }

    /// Stops the server's transfers and drops the connection. Tabs keep their listing and show the server as disconnected;
    /// an unsaved server leaves the sidebar.
    pub fn disconnect_server(&mut self, id: &ServerId) {
        for transfer in self.transfers.on_server(id) {
            self.transfers.cancel(transfer);
        }
        self.remotes.connections.disconnect(id);
        self.forget_session_server(id);
    }

    pub fn reconnect_server(&mut self, id: &ServerId) {
        self.remotes.connections.disconnect(id);
        self.connect_server(id);
    }

    pub fn connection_state(&self, id: &ServerId) -> ConnectionState {
        self.remotes.connections.state(id)
    }

    /// Where opening `id` starts, following the `servers.reopen` setting.
    pub fn server_location(&self, id: &ServerId) -> Option<Location> {
        let profile = self.server(id)?;
        let last = self.remotes.book.last_folder(id);
        let path = match (self.settings.servers.reopen, last) {
            (ReopenFolder::LastFolder, Some(last)) => last.clone(),
            _ => profile.starting_folder.clone(),
        };
        Some(Location::Remote(RemoteLocation {
            kind: profile.kind(),
            server: id.clone(),
            path,
        }))
    }

    /// Opens a saved server in the active tab or a new one, connecting it.
    pub fn open_server(&mut self, id: &ServerId, new_tab: bool) {
        let Some(location) = self.server_location(id) else {
            return;
        };
        if new_tab {
            return self.new_tab(location);
        }
        self.navigate(location);
    }

    /// Rows for the Connect dialog's search box.
    pub fn connect_rows(&mut self, query: &str) -> Vec<ConnectRow> {
        let hosts = self.ssh_hosts();
        connect_rows(query, &self.remotes.book, &hosts)
    }

    fn ssh_hosts(&mut self) -> Vec<String> {
        if !self.settings.servers.show_ssh_config_hosts {
            return Vec::new();
        }
        self.remotes
            .ssh_hosts
            .get_or_insert_with(read_ssh_config_hosts)
            .clone()
    }

    /// The title of `tab` per the `servers.tab_title` setting; local tabs use the folder name.
    pub fn tab_title(&self, tab: &Tab) -> String {
        let Location::Remote(remote) = tab.location() else {
            return tab.title();
        };
        if remote.kind == ProviderKind::Portable && remote.path.is_root() {
            return crate::t("portable.device").to_owned();
        }
        if remote.kind == ProviderKind::Portable {
            return tab.title();
        }
        let name = self
            .server(&remote.server)
            .map_or_else(|| remote.server.to_string(), |p| p.name.clone());
        let folder = (!remote.path.is_root()).then(|| tab.title());
        remote_tab_title(self.settings.servers.tab_title, &name, folder.as_deref())
    }

    /// What the tab's file system can do right now. A remote tab that is not live can do nothing.
    pub fn tab_caps(&self, tab: &Tab) -> Caps {
        let Location::Remote(remote) = tab.location() else {
            return Caps::LOCAL;
        };
        self.remotes
            .connections
            .live(&remote.server)
            .map_or(Caps::NONE, |fs| fs.caps())
    }

    pub fn active_caps(&self) -> Caps {
        self.tab_caps(self.active())
    }

    pub(super) fn apply_remote_events(&mut self) -> bool {
        let timeout = Duration::from_secs(self.settings.servers.keepalive_secs);
        let changed = self.remotes.connections.poll(timeout, &self.wake);
        let mut any = !changed.is_empty();
        for server in changed {
            self.on_connection_changed(&server);
        }
        any |= self.apply_test_results();
        any |= self.apply_remote_listings();
        any
    }

    fn apply_test_results(&mut self) -> bool {
        let mut any = false;
        while let Ok((token, result)) = self.remotes.test_rx.try_recv() {
            self.remotes.tests.insert(token, result);
            any = true;
        }
        any
    }

    /// Lists the folders of every tab on `server` once it is live; a failed attempt fails the tabs still waiting.
    fn on_connection_changed(&mut self, server: &ServerId) {
        let state = self.remotes.connections.state(server);
        for tab_id in self.tab_ids_on(server) {
            match &state {
                ConnectionState::Live => self.list_remote_tab(tab_id),
                ConnectionState::Lost(reason) => self.fail_waiting_tab(tab_id, reason),
                ConnectionState::Connecting | ConnectionState::Disconnected => {}
            }
        }
    }

    pub(super) fn tab_ids_on(&self, server: &ServerId) -> Vec<u64> {
        let on_server = |tab: &&Tab| matches!(tab.location(), Location::Remote(remote) if remote.server == *server);
        self.windows
            .iter()
            .flat_map(|window| window.tabs.iter().filter(on_server).map(Tab::id))
            .collect()
    }

    fn fail_waiting_tab(&mut self, tab_id: u64, reason: &str) {
        let Some((w, index)) = self.find_tab(tab_id) else {
            return;
        };
        let tab = &mut self.windows[w].tabs[index];
        if matches!(tab.state(), LoadState::Loading) {
            tab.apply_load(tab.generation(), Err(reason.to_owned()));
        }
    }

    /// Entry point of `start_load` for tabs that are not on this machine.
    pub(super) fn load_remote_tab(&mut self, w: usize, index: usize, intent: Intent) {
        let Location::Remote(remote) = self.windows[w].tabs[index].location().clone() else {
            return;
        };
        if remote.kind == ProviderKind::Portable {
            return self.load_portable_tab(w, index, &remote.server);
        }
        let live = self.remotes.connections.live(&remote.server).is_some();
        if intent == Intent::Passive && !live {
            return self.show_disconnected(w, index);
        }
        let tab = &mut self.windows[w].tabs[index];
        let generation = match intent {
            Intent::Passive => tab.begin_reload(),
            Intent::Navigate => tab.begin_load(),
        };
        if self.server(&remote.server).is_none() {
            let message = crate::t("error.unknown_server").to_owned();
            self.windows[w].tabs[index].apply_load(generation, Err(message));
            return;
        }
        if live {
            return self.list_remote_tab(self.windows[w].tabs[index].id());
        }
        self.connect_server(&remote.server);
    }

    /// A tab without a listing says it is not connected; one with a listing keeps showing it.
    fn show_disconnected(&mut self, w: usize, index: usize) {
        let tab = &mut self.windows[w].tabs[index];
        if matches!(tab.state(), LoadState::Loaded(_)) {
            return;
        }
        let generation = tab.begin_load();
        let message = crate::t("error.not_connected").to_owned();
        tab.apply_load(generation, Err(message));
    }

    /// Lists the tab's folder through its live connection under the tab's current generation.
    pub(super) fn list_remote_tab(&mut self, tab_id: u64) {
        let Some((w, index)) = self.find_tab(tab_id) else {
            return;
        };
        let tab = &self.windows[w].tabs[index];
        let Location::Remote(remote) = tab.location().clone() else {
            return;
        };
        let Some((fs, attempt)) = self.remotes.connections.live_attempt(&remote.server) else {
            return;
        };
        let (tx, wake) = (self.remotes.listed_tx.clone(), Arc::clone(&self.wake));
        let generation = tab.generation();
        thread::spawn(move || {
            let result = list_remote_view(fs.as_ref(), &remote.path);
            let _ = tx.send(RemoteListed {
                tab_id,
                generation,
                server: remote.server,
                attempt,
                result,
            });
            wake();
        });
    }

    fn apply_remote_listings(&mut self) -> bool {
        let mut changed = false;
        while let Ok(done) = self.remotes.listed_rx.try_recv() {
            changed |= self.apply_remote_listing(done);
        }
        changed
    }

    fn apply_remote_listing(&mut self, done: RemoteListed) -> bool {
        let Some((w, index)) = self.find_tab(done.tab_id) else {
            return false;
        };
        let ok = done.result.is_ok();
        if let Err(err) = &done.result
            && err.is_connection_lost()
        {
            let reason = err.to_string();
            self.remotes
                .connections
                .mark_lost(&done.server, done.attempt, &reason);
            return self.keep_or_fail(w, index, &done);
        }
        let tab = &mut self.windows[w].tabs[index];
        let result = done.result.map_err(|err| err.to_string());
        let changed = tab.apply_load(done.generation, result);
        let visited = changed.then(|| tab.take_visit(ok)).flatten();
        if let Some(folder) = visited {
            self.record_recent(folder.clone());
            self.remember_server(&folder);
        }
        changed
    }

    /// A tab that already shows a listing keeps it, now stale; one that never loaded shows the error.
    fn keep_or_fail(&mut self, w: usize, index: usize, done: &RemoteListed) -> bool {
        let tab = &mut self.windows[w].tabs[index];
        if matches!(tab.state(), LoadState::Loaded(_)) {
            return true;
        }
        let message = done.result.as_ref().err().map(ToString::to_string);
        tab.apply_load(done.generation, Err(message.unwrap_or_default()))
    }

    fn remember_server(&mut self, folder: &Location) {
        let Location::Remote(remote) = folder else {
            return;
        };
        if self.remotes.book.remember(&remote.server, &remote.path) {
            self.save_servers();
        }
    }

    /// Writes the non-blank `secrets` to the keychain on a worker. Until the next dial they are also handed to it
    /// directly, because that dial may start before the write has finished.
    pub(super) fn store_secrets(&mut self, id: ServerId, secrets: Secrets) {
        if secrets.is_blank() {
            return;
        }
        self.remotes.connections.stage_secrets(&id, &secrets);
        let tx = self.error_tx.clone();
        let wake = Arc::clone(&self.wake);
        thread::spawn(move || {
            let Err(err) = store_secrets_unless_blank(&id, &secrets) else {
                return;
            };
            let message = crate::tr("error.keychain_failed", &[("error", &err.to_string())]);
            let _ = tx.send(message);
            wake();
        });
    }

    pub(super) fn save_servers(&mut self) {
        let Some(path) = self.remotes.book_path.clone() else {
            return;
        };
        let saved = self.remotes.book.save_to(&path);
        self.report_save("servers", saved);
    }
}

fn run_test(profile: &ServerProfile, entered: &Secrets) -> TestResult {
    let stored = load_secrets(profile).map_err(|e| e.to_string())?;
    test_connection(profile, &stored.overlaid_with(entered))
        .map(|report| report.elapsed)
        .map_err(|e| e.to_string())
}

/// `folder` is `None` at the root of the server, where the folder name would only repeat the server.
pub(crate) fn remote_tab_title(setting: TabTitle, server: &str, folder: Option<&str>) -> String {
    match (setting, folder) {
        (TabTitle::Server, _) | (TabTitle::ServerFolder | TabTitle::Folder, None) => {
            server.to_owned()
        }
        (TabTitle::Folder, Some(folder)) => folder.to_owned(),
        (TabTitle::ServerFolder, Some(folder)) => format!("{server} · {folder}"),
    }
}

/// Lists a remote folder into the same view model local folders use.
fn list_remote_view(fs: &dyn FileSystem, path: &RemotePath) -> Result<DirView, FsError> {
    let started = Instant::now();
    let listed_at = SystemTime::now();
    let listing = fs.list(path)?;
    let listed = Listed {
        listing,
        storage: StorageKind::Remote,
        strategy: Strategy::for_kind(StorageKind::Remote, 1),
    };
    Ok(DirView::new(
        std::path::PathBuf::from(path.as_str()),
        listed,
        started.elapsed(),
        None,
        listed_at,
    ))
}

#[cfg(test)]
mod edge_tests {
    use super::*;
    use crate::servers::fixtures::{remote_at, sid};

    fn explorer() -> (tempfile::TempDir, Explorer) {
        let dir = tempfile::tempdir().unwrap();
        let ex = Explorer::new(dir.path().to_path_buf(), || {});
        (dir, ex)
    }

    #[test]
    fn an_unknown_server_is_neither_opened_connected_nor_removed() {
        let (dir, mut ex) = explorer();
        let id = sid("ghost");
        ex.open_server(&id, true);
        ex.connect_server(&id);
        ex.remove_server(&id);
        assert_eq!(ex.windows[0].tabs.len(), 1);
        assert_eq!(ex.active().folder_path(), dir.path());
        assert_eq!(ex.connection_state(&id), ConnectionState::Disconnected);
    }

    #[test]
    fn a_device_tab_is_titled_after_its_folder_or_as_a_device() {
        let (_dir, mut ex) = explorer();
        let device = |path| {
            Location::Remote(RemoteLocation {
                kind: ProviderKind::Portable,
                ..remote_at("phone", path)
            })
        };
        ex.navigate(device("/"));
        assert_eq!(ex.tab_title(ex.active()), crate::t("portable.device"));
        ex.navigate(device("/DCIM"));
        assert_eq!(ex.tab_title(ex.active()), "DCIM");
    }

    #[test]
    fn a_tab_that_never_listed_shows_why_the_connection_was_lost() {
        let (_dir, mut ex) = explorer();
        let tab = ex.active_mut();
        let generation = tab.begin_load();
        let done = RemoteListed {
            tab_id: tab.id(),
            generation,
            server: sid("srv"),
            attempt: 0,
            result: Err(FsError::NotFound),
        };
        assert!(ex.keep_or_fail(0, 0, &done));
        let LoadState::Failed(text) = ex.active().state() else {
            panic!("expected a failure");
        };
        assert_eq!(*text, FsError::NotFound.to_string());
    }
}
