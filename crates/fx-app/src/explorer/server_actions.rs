//! What the sidebar's server entries, the path bar's machine chip and the connection banner do.

use super::Explorer;
use crate::remote_paths::remote_of;
use crate::servers::{
    BannerInput, ConnectionBanner, Crumb, DisconnectImpact, Liveness, MachineChip,
    RemoteDeletePrompt, ServerAction, ServerEntry, ServerMenuContext, ServerMenuEntry,
    connection_banner, disconnect_impact, launch_terminal, profile_identity, provider_label,
    remote_breadcrumbs, remote_delete_prompt, server_entries, server_menu, status_text,
};
use crate::settings::home_dir;
use crate::tab::{LoadState, Tab};
use fx_core::{Location, ProviderKind, RemoteLocation, RemotePath, ServerId};
use fx_remote::{Secrets, ServerConfig, ServerProfile};
use std::io;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, SystemTime};

/// What the UI still has to do after [`Explorer::run_server_action`].
#[derive(Debug)]
pub enum ServerFollowUp {
    Edit(ServerId),
    OtherPane(ServerId),
    ConfirmDisconnect(ServerId, DisconnectImpact),
    /// A connection test runs; fetch its result with [`Explorer::take_test_result`].
    TestStarted(u64),
}

impl Explorer {
    pub fn server_entries(&self) -> Vec<ServerEntry> {
        let remotes = &self.remotes;
        server_entries(&remotes.book.servers, &remotes.session, |id| {
            remotes.connections.state(id)
        })
    }

    /// The menu of a server; `has_panes` says whether "Open in other pane" makes sense.
    pub fn server_menu(&self, id: &ServerId, has_panes: bool) -> Vec<ServerMenuEntry> {
        let Some(profile) = self.server(id) else {
            return Vec::new();
        };
        server_menu(&ServerMenuContext {
            saved: self.is_saved_server(id),
            kind: profile.kind(),
            liveness: Liveness::from(&self.connection_state(id)),
            has_panes,
            has_last_folder: self.remotes.book.last_folder(id).is_some(),
        })
    }

    pub fn is_saved_server(&self, id: &ServerId) -> bool {
        self.remotes.book.profile(id).is_some()
    }

    /// Runs what needs no dialog. Edit, other pane, a confirmed disconnect and the test result are left to the UI.
    pub fn run_server_action(
        &mut self,
        id: &ServerId,
        action: ServerAction,
    ) -> Option<ServerFollowUp> {
        match action {
            ServerAction::OpenInNewTab => self.open_server(id, true),
            ServerAction::OpenStartingFolder => self.open_server_folder(id, true),
            ServerAction::OpenLastFolder => self.open_server_folder(id, false),
            ServerAction::OpenSshTerminal => self.open_ssh_terminal(id),
            ServerAction::Edit => return Some(ServerFollowUp::Edit(id.clone())),
            ServerAction::OpenInOtherPane => return Some(ServerFollowUp::OtherPane(id.clone())),
            ServerAction::Test => return self.test_saved_server(id),
            ServerAction::Disconnect => return self.disconnect_or_confirm(id),
            ServerAction::Remove => self.remove_server_entry(id),
        }
        None
    }

    fn open_server_folder(&mut self, id: &ServerId, starting: bool) {
        let Some(profile) = self.server(id) else {
            return;
        };
        let path = match self.remotes.book.last_folder(id) {
            Some(last) if !starting => last.clone(),
            _ => profile.starting_folder.clone(),
        };
        let kind = profile.kind();
        let server = id.clone();
        self.navigate(Location::Remote(RemoteLocation { kind, server, path }));
    }

    fn test_saved_server(&mut self, id: &ServerId) -> Option<ServerFollowUp> {
        let profile = self.server(id)?.clone();
        let token = self.start_test_server(profile, Secrets::default());
        Some(ServerFollowUp::TestStarted(token))
    }

    fn disconnect_or_confirm(&mut self, id: &ServerId) -> Option<ServerFollowUp> {
        let impact = self.disconnect_impact(id);
        if impact.needs_confirm() {
            return Some(ServerFollowUp::ConfirmDisconnect(id.clone(), impact));
        }
        self.disconnect_server(id);
        None
    }

    /// The transfers and tabs that a disconnect of `id` would interrupt.
    pub fn disconnect_impact(&self, id: &ServerId) -> DisconnectImpact {
        let on_server = self.transfers.on_server(id);
        let infos: Vec<_> = self
            .transfers
            .infos()
            .into_iter()
            .filter(|info| on_server.contains(&info.id))
            .collect();
        disconnect_impact(&infos, self.tab_ids_on(id).len())
    }

    /// Lists `profile` in the sidebar until it is disconnected, without saving it. Non-blank secrets go to the keychain
    /// and are deleted again when the server leaves the sidebar.
    pub fn add_session_server(&mut self, profile: ServerProfile, secrets: Secrets) {
        self.store_secrets(profile.id.clone(), secrets);
        self.remotes.session.retain(|known| known.id != profile.id);
        self.remotes.session.push(profile);
    }

    pub(super) fn forget_session_server(&mut self, id: &ServerId) {
        let Some(at) = self.remotes.session.iter().position(|p| p.id == *id) else {
            return;
        };
        let profile = self.remotes.session.remove(at);
        if self.remotes.book.profile(id).is_some() {
            return;
        }
        thread::spawn(move || {
            if let Err(err) = fx_remote::delete_secrets(&profile) {
                log::warn!("cannot delete the secrets of {}: {err}", profile.id);
            }
        });
    }

    /// "Remove saved server" forgets the profile; "Remove from sidebar" closes the server's tabs and disconnects it.
    pub fn remove_server_entry(&mut self, id: &ServerId) {
        if self.remotes.book.profile(id).is_some() {
            return self.remove_server(id);
        }
        self.close_server_tabs(id);
        self.disconnect_server(id);
    }

    /// Closes every tab on `id`. A window's last tab goes to the home folder instead.
    pub fn close_server_tabs(&mut self, id: &ServerId) {
        for tab_id in self.tab_ids_on(id) {
            self.close_or_leave(tab_id);
        }
    }

    fn close_or_leave(&mut self, tab_id: u64) {
        let Some((w, index)) = self.find_tab(tab_id) else {
            return;
        };
        if self.windows[w].tabs.len() > 1 {
            return self.remove_tab(w, index);
        }
        let home = home_dir().unwrap_or_else(|| PathBuf::from("/"));
        self.windows[w].tabs[index].navigate_to(Location::Local(home));
        self.start_visit(w, index);
    }

    fn open_ssh_terminal(&mut self, id: &ServerId) {
        let Some(command) = self.ssh_command(id) else {
            return self.report_terminal_error(crate::t("servers.terminal_invalid"));
        };
        let Err(err) = launch_terminal(&command) else {
            return;
        };
        let message = match err.kind() {
            io::ErrorKind::NotFound => crate::t("servers.terminal_missing").to_owned(),
            _ => crate::tr("servers.terminal_failed", &[("error", &err.to_string())]),
        };
        self.report_terminal_error(message);
    }

    fn report_terminal_error(&self, message: impl Into<String>) {
        let _ = self.error_tx.send(message.into());
    }

    /// `ssh` for the folder the user is in on `id`, or else where opening the server starts.
    fn ssh_command(&self, id: &ServerId) -> Option<Vec<String>> {
        let ServerConfig::Ssh {
            host_or_alias,
            port,
        } = &self.server(id)?.config
        else {
            return None;
        };
        let dir = self.terminal_folder(id)?;
        fx_remote::ssh_terminal_command(host_or_alias, *port, &dir)
    }

    fn terminal_folder(&self, id: &ServerId) -> Option<RemotePath> {
        let here = match self.active().location() {
            Location::Remote(remote) if remote.server == *id => Some(remote.path.clone()),
            _ => None,
        };
        here.or_else(|| match self.server_location(id)? {
            Location::Remote(remote) => Some(remote.path),
            Location::Local(_) => None,
        })
    }

    /// The colour of the server behind a remote tab, for its dot.
    pub fn tab_color(&self, tab: &Tab) -> Option<&str> {
        let Location::Remote(remote) = tab.location() else {
            return None;
        };
        self.server(&remote.server)?.color.as_deref()
    }

    pub fn machine_chip(&self, tab: &Tab) -> Option<MachineChip> {
        let Location::Remote(remote) = tab.location() else {
            return None;
        };
        let profile = self.server(&remote.server);
        Some(MachineChip {
            server: remote.server.clone(),
            name: profile.map_or_else(|| remote.server.to_string(), |p| p.name.clone()),
            kind: remote.kind,
            color: profile.and_then(|p| p.color.clone()),
            liveness: Liveness::from(&self.connection_state(&remote.server)),
            saved: self.is_saved_server(&remote.server),
        })
    }

    /// The crumbs after the machine chip; empty for a local tab.
    pub fn tab_breadcrumbs(&self, tab: &Tab) -> Vec<Crumb> {
        match tab.location() {
            Location::Remote(remote) => remote_breadcrumbs(remote),
            Location::Local(_) => Vec::new(),
        }
    }

    pub fn connection_banner(&self, tab: &Tab) -> Option<ConnectionBanner> {
        let remote = served(tab)?;
        let state = self.connection_state(&remote.server);
        let name = self.server(&remote.server).map(|p| p.name.as_str());
        connection_banner(&BannerInput {
            name: name.unwrap_or(remote.server.as_str()),
            location: remote,
            state: &state,
            listing_age: listing_age(tab),
        })
    }

    /// Protocol, identity and state for the status bar; `None` for a local tab.
    pub fn remote_status(&self, tab: &Tab) -> Option<String> {
        let remote = served(tab)?;
        let identity = self.server(&remote.server).map(profile_identity);
        Some(status_text(
            remote.kind,
            identity.as_deref().unwrap_or(remote.server.as_str()),
            &self.connection_state(&remote.server),
            listing_age(tab),
        ))
    }

    /// "Cancel" on the connection banner: abandons the navigation that did not connect and returns to the previous folder.
    pub fn cancel_remote_navigation(&mut self) {
        if self.active().can_back() {
            self.back();
        }
    }

    /// The confirmation for deleting `paths` on a server; `None` for local paths or where nothing can be deleted.
    /// A device without a saved profile is named by its provider.
    pub fn remote_delete_prompt(&self, paths: &[PathBuf]) -> Option<RemoteDeletePrompt> {
        let remote = remote_of(paths.first()?)?;
        let caps = self.remotes.connections.live(&remote.server)?.caps();
        let name = self.server(&remote.server).map_or_else(
            || provider_label(remote.kind),
            |profile| profile.name.as_str(),
        );
        caps.writable
            .then(|| remote_delete_prompt(caps, name, paths.len()))
    }

    pub fn provider_name(&self, id: &ServerId) -> Option<&'static str> {
        Some(provider_label(self.server(id)?.kind()))
    }
}

/// The location of a tab on a saved or session server; a portable device has no connection to report on.
fn served(tab: &Tab) -> Option<&RemoteLocation> {
    match tab.location() {
        Location::Remote(remote) if remote.kind != ProviderKind::Portable => Some(remote),
        _ => None,
    }
}

/// How old the listing is that the tab still shows.
fn listing_age(tab: &Tab) -> Option<Duration> {
    let LoadState::Loaded(view) = tab.state() else {
        return None;
    };
    SystemTime::now().duration_since(view.listed_at).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer::tests::settle;
    use crate::servers::fixtures::{FakeDialer, FakeFs, remote_at, sid, ssh};
    use crate::servers::{ConnectionManager, FormDraft, FormKind};
    use fx_core::{Caps, LocalFs};
    use std::time::Instant;

    fn explorer() -> (tempfile::TempDir, Explorer) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let mut ex = Explorer::new(dir.path().to_path_buf(), || {});
        settle(&mut ex);
        let dialer = FakeDialer::new(FakeFs::new(Caps::LOCAL));
        ex.remotes.connections = ConnectionManager::new(dialer as _);
        ex.remotes.book.upsert(ssh("srv"));
        (dir, ex)
    }

    fn sub(dir: &tempfile::TempDir) -> RemoteLocation {
        RemoteLocation {
            path: LocalFs::remote_path(&dir.path().join("sub")).unwrap(),
            ..remote_at("srv", "/")
        }
    }

    fn active_path(ex: &Explorer) -> RemotePath {
        match ex.active().location() {
            Location::Remote(remote) => remote.path.clone(),
            Location::Local(path) => panic!("local tab at {}", path.display()),
        }
    }

    #[test]
    fn a_server_folder_opens_at_the_start_or_where_it_was_left() {
        let (dir, mut ex) = explorer();
        ex.navigate(Location::Remote(sub(&dir)));
        settle(&mut ex);
        ex.run_server_action(&sid("srv"), ServerAction::OpenStartingFolder);
        assert!(active_path(&ex).is_root());
        ex.run_server_action(&sid("srv"), ServerAction::OpenLastFolder);
        assert_eq!(active_path(&ex), sub(&dir).path);
        ex.run_server_action(&sid("ghost"), ServerAction::OpenLastFolder);
        assert_eq!(active_path(&ex), sub(&dir).path);
    }

    #[test]
    fn open_in_new_tab_adds_a_tab_on_the_server() {
        let (_dir, mut ex) = explorer();
        ex.run_server_action(&sid("srv"), ServerAction::OpenInNewTab);
        assert_eq!(ex.windows[0].tabs.len(), 2);
        assert!(ex.active().location().is_remote());
    }

    #[test]
    fn testing_a_saved_server_hands_back_a_token_for_the_result() {
        let (_dir, mut ex) = explorer();
        assert!(
            ex.run_server_action(&sid("ghost"), ServerAction::Test)
                .is_none()
        );
        let mut draft = FormDraft::new(FormKind::Ftp);
        draft.host = "127.0.0.1".to_owned();
        draft.port = "1".to_owned();
        draft.name = "files".to_owned();
        draft.anonymous = true;
        let profile = ex.draft_profile(&draft).unwrap();
        let id = profile.id.clone();
        ex.remotes.book.upsert(profile);
        let Some(ServerFollowUp::TestStarted(token)) =
            ex.run_server_action(&id, ServerAction::Test)
        else {
            panic!("no test was started");
        };
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            assert!(Instant::now() < deadline, "the test did not finish");
            ex.poll();
            if let Some(result) = ex.take_test_result(token) {
                assert!(result.is_err());
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn removing_an_unsaved_entry_sends_the_last_tab_home() {
        let (_dir, mut ex) = explorer();
        ex.navigate(Location::Remote(remote_at("ghost", "/")));
        settle(&mut ex);
        ex.run_server_action(&sid("ghost"), ServerAction::Remove);
        assert_eq!(ex.windows[0].tabs.len(), 1);
        assert!(!ex.active().location().is_remote());
        ex.close_or_leave(u64::MAX);
        assert_eq!(ex.windows[0].tabs.len(), 1);
    }

    // Only the refusing paths run: a valid SSH profile would start a real terminal.
    #[test]
    fn a_terminal_for_a_server_without_ssh_reports_an_error() {
        let (_dir, mut ex) = explorer();
        ex.run_server_action(&sid("ghost"), ServerAction::OpenSshTerminal);
        assert_eq!(
            ex.error_rx.try_recv().unwrap(),
            crate::t("servers.terminal_invalid")
        );
    }

    #[test]
    fn the_ssh_command_starts_in_the_folder_the_user_is_in() {
        let (dir, mut ex) = explorer();
        assert!(ex.terminal_folder(&sid("srv")).unwrap().is_root());
        assert!(ex.ssh_command(&sid("ghost")).is_none());
        ex.navigate(Location::Remote(sub(&dir)));
        assert_eq!(ex.terminal_folder(&sid("srv")), Some(sub(&dir).path));
        let command = ex.ssh_command(&sid("srv")).unwrap();
        assert_eq!(command[0], "ssh");
        assert!(command.iter().any(|arg| arg.contains("srv.example")));
    }

    #[test]
    fn a_server_tab_takes_the_colour_of_its_profile() {
        let (_dir, mut ex) = explorer();
        assert_eq!(ex.tab_color(ex.active()), None);
        let mut red = ssh("srv");
        red.color = Some("#ff0000".to_owned());
        ex.remotes.book.upsert(red);
        ex.navigate(Location::Remote(remote_at("srv", "/")));
        assert_eq!(ex.tab_color(ex.active()), Some("#ff0000"));
    }

    #[test]
    fn a_portable_device_has_no_connection_to_report() {
        let (dir, mut ex) = explorer();
        let device = RemoteLocation {
            kind: ProviderKind::Portable,
            path: LocalFs::remote_path(dir.path()).unwrap(),
            ..remote_at("phone", "/")
        };
        ex.navigate(Location::Remote(device));
        assert!(ex.connection_banner(ex.active()).is_none());
        assert!(ex.remote_status(ex.active()).is_none());
        assert!(ex.active().location().is_remote());
    }
}
