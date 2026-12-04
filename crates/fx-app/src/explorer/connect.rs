//! What the Connect dialog does to the explorer: test, save, connect and sign in a form draft.

use super::Explorer;
use crate::servers::{
    ConnectRow, ConnectTarget, DraftError, DriveSignIn, FormDraft, FormKind, SignInResult, sign_out,
};
use fx_core::ServerId;
use fx_remote::{Secrets, ServerConfig, ServerProfile, cancel_sign_in};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime};

impl Explorer {
    /// The profile `draft` describes, under its own id when editing and a fresh one otherwise.
    pub fn draft_profile(&self, draft: &FormDraft) -> Result<ServerProfile, DraftError> {
        draft.validate()?;
        let id = draft
            .editing
            .clone()
            .unwrap_or_else(|| self.new_server_id(&draft.display_name()));
        draft.to_profile(id)
    }

    /// Starts a connection test; see [`Explorer::take_test_result`].
    pub fn test_draft(&mut self, draft: &FormDraft) -> Result<u64, DraftError> {
        let profile = self.draft_profile(draft)?;
        Ok(self.start_test_server(profile, draft.secrets()))
    }

    pub fn save_draft(&mut self, draft: &FormDraft) -> Result<ServerId, DraftError> {
        let profile = self.draft_profile(draft)?;
        let id = profile.id.clone();
        self.save_server(profile, draft.secrets());
        Ok(id)
    }

    /// Saves the draft and opens the server in the active tab.
    pub fn save_and_open_draft(&mut self, draft: &FormDraft) -> Result<(), DraftError> {
        let id = self.save_draft(draft)?;
        self.open_server(&id, false);
        Ok(())
    }

    pub fn start_drive_sign_in(&mut self, draft: &FormDraft) -> Result<DriveSignIn, DraftError> {
        let profile = self.draft_profile(draft)?;
        let server = profile.id.clone();
        let wake = Arc::clone(&self.wake);
        let secret = draft.client_secret.clone();
        let token = self.remotes.sign_ins.start(profile, secret, wake);
        Ok(DriveSignIn { server, token })
    }

    pub fn cancel_drive_sign_in(&self, server: &ServerId) {
        cancel_sign_in(server);
    }

    pub fn take_drive_sign_in(&mut self, token: u64) -> Option<SignInResult> {
        self.remotes.sign_ins.take(token)
    }

    /// Saves the signed-in account's profile and opens its My Drive. The tokens are in the keychain already.
    pub fn finish_drive_sign_in(
        &mut self,
        draft: &FormDraft,
        server: &ServerId,
        email: &str,
    ) -> Result<(), DraftError> {
        let mut signed_in = draft.clone();
        signed_in.account_email = email.to_owned();
        let profile = signed_in.to_profile(server.clone())?;
        self.save_server(profile, Secrets::new());
        self.open_server(server, false);
        Ok(())
    }

    /// Removes a Google account: Google forgets the token first, then the profile and keychain entries go.
    pub fn remove_server_and_sign_out(&mut self, id: &ServerId) {
        let Some(profile) = self.detach_server(id) else {
            return;
        };
        let (tx, wake) = (self.error_tx.clone(), Arc::clone(&self.wake));
        thread::spawn(move || {
            let Err(reason) = sign_out(&profile) else {
                return;
            };
            let message = crate::tr(
                "connect.sign_out_failed",
                &[("name", &profile.name), ("reason", &reason)],
            );
            let _ = tx.send(message);
            wake();
        });
    }

    /// Removes a saved server; a Google account is signed out first.
    pub fn remove_saved_server(&mut self, id: &ServerId) {
        let is_drive = self
            .server(id)
            .is_some_and(|profile| matches!(profile.config, ServerConfig::GoogleDrive { .. }));
        if is_drive {
            return self.remove_server_and_sign_out(id);
        }
        self.remove_server(id);
    }

    /// The connection type a row of the Connect dialog leads to; an SMB share has none.
    pub fn connect_row_kind(&self, row: &ConnectRow) -> Option<FormKind> {
        match &row.target {
            ConnectTarget::Server(id) => self.server(id).map(|p| FormKind::of(&p.config)),
            ConnectTarget::Draft(draft) => Some(FormKind::of(&draft.config)),
            ConnectTarget::NetworkShare(_) => None,
        }
    }

    /// Moves a saved server in the list, which is also the sidebar order.
    pub fn move_server(&mut self, from: usize, to: usize) {
        if self.remotes.book.move_server(from, to) {
            self.save_servers();
        }
    }

    pub fn forget_recent_server(&mut self, id: &ServerId) {
        if self.remotes.book.forget_recent(id) {
            self.save_servers();
        }
    }

    /// When the server was last opened. Only the recently opened servers are known.
    pub fn server_last_used(&self, id: &ServerId) -> Option<SystemTime> {
        let recent = self.remotes.book.recent.iter().find(|r| r.server == *id)?;
        (recent.opened > 0).then(|| SystemTime::UNIX_EPOCH + Duration::from_secs(recent.opened))
    }
}
