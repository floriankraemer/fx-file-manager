//! Google Drive sign-in and sign-out, run on worker threads so the dialog stays responsive.

use fx_core::ServerId;
use fx_remote::{
    ServerProfile, delete_secrets, load_secrets, revoke_sign_in, sign_in, store_secret,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

/// A Google sign-in waiting for the browser.
pub struct DriveSignIn {
    pub server: ServerId,
    pub token: u64,
}

/// The signed-in account's email, or why signing in failed.
pub type SignInResult = Result<String, String>;

pub struct SignIns {
    tx: Sender<(u64, SignInResult)>,
    rx: Receiver<(u64, SignInResult)>,
    done: HashMap<u64, SignInResult>,
    next: u64,
}

impl SignIns {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self {
            tx,
            rx,
            done: HashMap::new(),
            next: 0,
        }
    }

    /// Opens the browser and waits for the user on a worker thread. An empty `entered_secret` falls back to the stored one.
    pub fn start(
        &mut self,
        profile: ServerProfile,
        entered_secret: String,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> u64 {
        let token = self.next;
        self.next += 1;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send((token, run(&profile, &entered_secret)));
            wake();
        });
        token
    }

    pub fn take(&mut self, token: u64) -> Option<SignInResult> {
        while let Ok((done, result)) = self.rx.try_recv() {
            self.done.insert(done, result);
        }
        self.done.remove(&token)
    }
}

/// On success the client secret and the refresh token are already in the keychain.
fn run(profile: &ServerProfile, entered_secret: &str) -> SignInResult {
    let fx_remote::ServerConfig::GoogleDrive { client_id, .. } = &profile.config else {
        return Err(crate::t("connect.drive.not_drive").to_owned());
    };
    let secret = client_secret(profile, entered_secret)?;
    let signed = sign_in(&profile.id, client_id, &secret).map_err(|e| e.to_string())?;
    store_secret(&profile.id, "client_secret", &secret).map_err(|e| e.to_string())?;
    store_secret(&profile.id, "refresh_token", &signed.refresh_token).map_err(|e| e.to_string())?;
    Ok(signed.email)
}

fn client_secret(profile: &ServerProfile, entered: &str) -> Result<String, String> {
    if !entered.is_empty() {
        return Ok(entered.to_owned());
    }
    let stored = load_secrets(profile).map_err(|e| e.to_string())?;
    stored
        .get("client_secret")
        .map(str::to_owned)
        .ok_or_else(|| crate::t("connect.error.client_secret").to_owned())
}

/// Revokes the refresh token at Google, then forgets every secret. Secrets are deleted even when revoking fails.
pub fn sign_out(profile: &ServerProfile) -> Result<(), String> {
    let revoked = revoke(profile);
    if let Err(err) = delete_secrets(profile) {
        log::warn!("cannot delete the secrets of {}: {err}", profile.id);
    }
    revoked
}

fn revoke(profile: &ServerProfile) -> Result<(), String> {
    let stored = load_secrets(profile).map_err(|e| e.to_string())?;
    let Some(token) = stored.get("refresh_token") else {
        return Ok(());
    };
    revoke_sign_in(token).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::servers::fixtures::profile;
    use fx_remote::ServerConfig;

    fn drive() -> ServerProfile {
        profile(
            "fx-test-no-such-account",
            ServerConfig::GoogleDrive {
                account_email: String::new(),
                client_id: "client".to_owned(),
            },
        )
    }

    #[test]
    fn a_typed_client_secret_wins_over_the_stored_one() {
        assert_eq!(client_secret(&drive(), "typed"), Ok("typed".to_owned()));
    }

    #[test]
    fn without_any_client_secret_sign_in_stops_before_the_browser() {
        assert!(run(&drive(), "").is_err());
    }
}
