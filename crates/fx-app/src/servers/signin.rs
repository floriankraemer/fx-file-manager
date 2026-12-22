//! Google Drive sign-in and sign-out, run on worker threads so the dialog stays responsive.

use fx_core::ServerId;
use fx_remote::{
    Secrets, ServerProfile, SignedIn, delete_secrets, load_secrets, revoke_sign_in, sign_in,
    store_secret,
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
    let secret = client_secret(entered_secret, || stored_secrets(profile))?;
    let signed = sign_in(&profile.id, client_id, &secret).map_err(|e| e.to_string())?;
    remember(signed, &secret, |name, value| {
        store_secret(&profile.id, name, value).map_err(|e| e.to_string())
    })
}

fn remember(
    signed: SignedIn,
    client_secret: &str,
    store: impl Fn(&str, &str) -> Result<(), String>,
) -> SignInResult {
    store("client_secret", client_secret)?;
    store("refresh_token", &signed.refresh_token)?;
    Ok(signed.email)
}

fn stored_secrets(profile: &ServerProfile) -> Result<Secrets, String> {
    load_secrets(profile).map_err(|e| e.to_string())
}

fn client_secret(
    entered: &str,
    stored: impl FnOnce() -> Result<Secrets, String>,
) -> Result<String, String> {
    if !entered.is_empty() {
        return Ok(entered.to_owned());
    }
    stored()?
        .get("client_secret")
        .map(str::to_owned)
        .ok_or_else(|| crate::t("connect.error.client_secret").to_owned())
}

/// Revokes the refresh token at Google, then forgets every secret. Secrets are deleted even when revoking fails.
pub fn sign_out(profile: &ServerProfile) -> Result<(), String> {
    let revoked = stored_secrets(profile).and_then(|stored| {
        revoke(&stored, |token| {
            revoke_sign_in(token).map_err(|e| e.to_string())
        })
    });
    forget(profile, revoked, || {
        delete_secrets(profile).map_err(|e| e.to_string())
    })
}

fn revoke(
    stored: &Secrets,
    at_google: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    stored.get("refresh_token").map_or(Ok(()), at_google)
}

fn forget(
    profile: &ServerProfile,
    revoked: Result<(), String>,
    delete: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if let Err(err) = delete() {
        log::warn!("cannot delete the secrets of {}: {err}", profile.id);
    }
    revoked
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
        let unused = || Err("keychain read".to_owned());
        assert_eq!(client_secret("typed", unused), Ok("typed".to_owned()));
    }

    #[test]
    fn an_empty_field_falls_back_to_the_stored_client_secret() {
        let stored = || Ok(Secrets::new().with("client_secret", "kept"));
        assert_eq!(client_secret("", stored), Ok("kept".to_owned()));
        assert_eq!(
            client_secret("", || Ok(Secrets::new())),
            Err(crate::t("connect.error.client_secret").to_owned())
        );
        let locked = || Err("locked".to_owned());
        assert_eq!(client_secret("", locked), Err("locked".to_owned()));
    }

    fn signed_in() -> SignedIn {
        SignedIn {
            email: "a@example.com".to_owned(),
            refresh_token: "token".to_owned(),
        }
    }

    #[test]
    fn a_sign_in_is_remembered_with_both_secrets() {
        let kept = std::cell::RefCell::new(Vec::new());
        let email = remember(signed_in(), "secret", |name, value| {
            kept.borrow_mut().push(format!("{name}={value}"));
            Ok(())
        });
        assert_eq!(email, Ok("a@example.com".to_owned()));
        assert_eq!(
            kept.into_inner(),
            ["client_secret=secret", "refresh_token=token"]
        );
        let refused = remember(signed_in(), "secret", |_, _| Err("locked".to_owned()));
        assert_eq!(refused, Err("locked".to_owned()));
    }

    #[test]
    fn only_a_stored_refresh_token_is_revoked() {
        let none = revoke(&Secrets::new(), |_| Err("called".to_owned()));
        assert_eq!(none, Ok(()));
        let stored = Secrets::new().with("refresh_token", "token");
        let failed = revoke(&stored, |token| Err(token.to_owned()));
        assert_eq!(failed, Err("token".to_owned()));
    }

    #[test]
    fn secrets_are_deleted_even_when_revoking_failed() {
        log::set_max_level(log::LevelFilter::Trace);
        let mut deleted = false;
        let result = forget(&drive(), Err("offline".to_owned()), || {
            deleted = true;
            Err("locked".to_owned())
        });
        assert!(deleted);
        assert_eq!(result, Err("offline".to_owned()));
    }

    #[test]
    fn without_any_client_secret_sign_in_stops_before_the_browser() {
        assert!(run(&drive(), "").is_err());
    }

    #[test]
    fn a_server_that_is_not_google_drive_cannot_sign_in() {
        let ssh = crate::servers::fixtures::ssh("srv");
        assert_eq!(
            run(&ssh, "secret"),
            Err(crate::t("connect.drive.not_drive").to_owned())
        );
    }
}
