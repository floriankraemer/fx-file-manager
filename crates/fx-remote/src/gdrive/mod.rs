//! Google Drive over the v3 REST API, behind [`FileSystem`].
//!
//! Paths start with one of three virtual folders: `My Drive`, `Shared drives` and `Shared with me`.
//! Sign-in is OAuth 2.0 with the user's own client (PKCE, loopback redirect); only a refresh token is kept.

mod api;
mod auth;
mod callback;
mod errors;
mod listing;
mod model;
mod ops;
mod read;
mod route;
mod signin;
mod state;
#[cfg(test)]
mod stub_tests;
mod tree;
mod write;

pub use signin::{SignedIn, cancel_sign_in, revoke_sign_in, sign_in};

use crate::profile::{ServerConfig, ServerProfile};
use crate::runtime::RemoteRuntime;
use crate::secrets::{Secrets, store_secret};
use auth::Credentials;
use fx_core::{
    ByteRange, Caps, FileSystem, FsError, FsResult, FsWriter, Listing, RemotePath, RemoveMode, Stat,
};
use state::Session;
use std::io::Read;
use std::sync::Arc;

const CAPS: Caps = Caps {
    writable: true,
    rename: true,
    set_permissions: false,
    server_copy: true,
    server_move: true,
    ranged_read: true,
    trash: true,
    open_with: false,
    max_streams: None,
};

struct GoogleDrive {
    session: Arc<Session>,
}

fn required<'a>(secrets: &'a Secrets, name: &str) -> FsResult<&'a str> {
    secrets
        .get(name)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| FsError::Auth(format!("no {name} saved for this Google Drive")))
}

/// Signs in when the keychain holds no refresh token yet, and keeps the new one there.
fn refresh_token_for(
    profile: &ServerProfile,
    client_id: &str,
    secrets: &Secrets,
) -> FsResult<String> {
    if let Some(token) = secrets.get("refresh_token").filter(|t| !t.is_empty()) {
        return Ok(token.to_owned());
    }
    let client_secret = required(secrets, "client_secret")?;
    let signed_in = sign_in(&profile.id, client_id, client_secret)?;
    store_secret(&profile.id, "refresh_token", &signed_in.refresh_token)
        .map_err(|e| FsError::Io(std::io::Error::other(e)))?;
    Ok(signed_in.refresh_token)
}

pub(crate) fn connect(
    profile: &ServerProfile,
    secrets: &Secrets,
    runtime: &'static RemoteRuntime,
) -> FsResult<Arc<dyn FileSystem>> {
    let ServerConfig::GoogleDrive { client_id, .. } = &profile.config else {
        return Err(FsError::Unsupported);
    };
    let credentials = Credentials {
        client_id: client_id.clone(),
        client_secret: required(secrets, "client_secret")?.to_owned(),
        refresh_token: refresh_token_for(profile, client_id, secrets)?,
    };
    let session = Session::new(runtime, credentials)?;
    session.block(session.api.account_email())?;
    Ok(Arc::new(GoogleDrive {
        session: Arc::new(session),
    }))
}

impl FileSystem for GoogleDrive {
    fn caps(&self) -> Caps {
        CAPS
    }

    fn list(&self, path: &RemotePath) -> FsResult<Listing> {
        self.session.block(self.session.list(path))
    }

    fn stat(&self, path: &RemotePath) -> FsResult<Stat> {
        self.session.block(self.session.stat(path))
    }

    fn open_read(&self, path: &RemotePath, range: ByteRange) -> FsResult<Box<dyn Read + Send>> {
        self.session.block(self.session.open_read(path, range))
    }

    fn create_new(&self, path: &RemotePath, _len_hint: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
        let writer = self.session.block(self.session.begin_write(path))?;
        Ok(Box::new(writer))
    }

    fn mkdir(&self, path: &RemotePath) -> FsResult<()> {
        self.session.block(self.session.mkdir(path))
    }

    fn rename(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        self.session.block(self.session.rename(from, to))
    }

    fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
        self.session.block(self.session.remove(path, mode))
    }

    fn keep_alive(&self) -> FsResult<()> {
        self.session.block(self.session.keep_alive())
    }

    fn server_copy(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        self.session.block(self.session.server_copy(from, to))
    }

    fn server_move(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        self.session.block(self.session.rename(from, to))
    }
}
