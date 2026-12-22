//! The interactive sign-in: browser, loopback redirect, PKCE code exchange, revoke on sign-out.

use super::api::{Api, http_client};
use super::auth::{Credentials, REVOKE_URL, SCOPE, http_call, oauth_client, token_error};
use super::callback::wait_for_code;
use super::errors::reqwest_error;
use super::route::reroute;
use crate::runtime::runtime;
use fx_core::{FsError, FsResult, ServerId};
use oauth2::{AuthorizationCode, CsrfToken, PkceCodeChallenge, Scope, TokenResponse};
use reqwest::header::CONTENT_TYPE;
use std::collections::BTreeMap;
use std::io;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Notify;

const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);

/// What a finished sign-in yields. The refresh token goes to the keychain, never to a profile.
pub struct SignedIn {
    pub email: String,
    pub refresh_token: String,
}

static PENDING: Mutex<BTreeMap<String, Arc<Notify>>> = Mutex::new(BTreeMap::new());

fn pending() -> std::sync::MutexGuard<'static, BTreeMap<String, Arc<Notify>>> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Registers a waiting sign-in for as long as it lives, so [`cancel_sign_in`] can reach it.
struct PendingSignIn {
    key: String,
    cancel: Arc<Notify>,
}

impl PendingSignIn {
    fn register(server: &ServerId) -> Self {
        let key = server.to_string();
        let cancel = Arc::new(Notify::new());
        pending().insert(key.clone(), cancel.clone());
        Self { key, cancel }
    }
}

impl Drop for PendingSignIn {
    fn drop(&mut self) {
        pending().remove(&self.key);
    }
}

/// Ends the sign-in of `server` that is waiting for the browser; no-op when none is.
pub fn cancel_sign_in(server: &ServerId) {
    if let Some(cancel) = pending().get(&server.to_string()) {
        cancel.notify_one();
    }
}

/// Opens the browser and blocks until the user finishes, cancels or the time runs out.
pub fn sign_in(server: &ServerId, client_id: &str, client_secret: &str) -> FsResult<SignedIn> {
    sign_in_with(server, client_id, client_secret, |url| {
        open_browser(url, |page| open::that_detached(page));
    })
}

pub(super) fn sign_in_with(
    server: &ServerId,
    client_id: &str,
    client_secret: &str,
    show: impl FnOnce(&str),
) -> FsResult<SignedIn> {
    let waiting = PendingSignIn::register(server);
    let flow = run(client_id, client_secret, waiting.cancel.clone(), show);
    runtime().block_on(flow)
}

fn open_browser(url: &str, launch: impl FnOnce(&str) -> io::Result<()>) {
    if let Err(e) = launch(url) {
        log::warn!("could not open the browser for the Google sign-in: {e}");
    }
    let without_query = url.split(['?', '#']).next().unwrap_or_default();
    log::info!("Google sign-in page: {without_query}");
}

async fn wait_for_browser(
    listener: &TcpListener,
    state: &str,
    cancel: &Notify,
) -> FsResult<String> {
    tokio::select! {
        result = wait_for_code(listener, state) => result,
        () = cancel.notified() => Err(FsError::Auth("sign-in cancelled".to_owned())),
        () = tokio::time::sleep(SIGN_IN_TIMEOUT) => Err(FsError::Auth("sign-in timed out".to_owned())),
    }
}

async fn run(
    client_id: &str,
    client_secret: &str,
    cancel: Arc<Notify>,
    show: impl FnOnce(&str),
) -> FsResult<SignedIn> {
    let http = http_client()?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let client = oauth_client(client_id, client_secret, Some(&redirect))?;
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, state) = client
        .authorize_url(CsrfToken::new_random)
        .add_scope(Scope::new(SCOPE.to_owned()))
        .set_pkce_challenge(challenge)
        .add_extra_param("access_type", "offline")
        .add_extra_param("prompt", "consent")
        .url();
    show(url.as_str());
    let code = wait_for_browser(&listener, state.secret(), &cancel).await?;
    let token = client
        .exchange_code(AuthorizationCode::new(code))
        .set_pkce_verifier(verifier)
        .request_async(&http_call(http.clone()))
        .await
        .map_err(token_error)?;
    let refresh_token = token
        .refresh_token()
        .map(|t| t.secret().clone())
        .ok_or_else(|| FsError::Auth("Google returned no refresh token".to_owned()))?;
    let credentials = Credentials {
        client_id: client_id.to_owned(),
        client_secret: client_secret.to_owned(),
        refresh_token: refresh_token.clone(),
    };
    let email = Api::new(http, credentials).account_email().await?;
    Ok(SignedIn {
        email,
        refresh_token,
    })
}

/// Tells Google to forget the refresh token. A token Google already considers invalid counts as revoked.
pub fn revoke_sign_in(refresh_token: &str) -> FsResult<()> {
    runtime().block_on(revoke(refresh_token))
}

async fn revoke(refresh_token: &str) -> FsResult<()> {
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("token", refresh_token)
        .finish();
    let http = http_client()?;
    let request = http
        .post(REVOKE_URL)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(body)
        .build()
        .map_err(reqwest_error)?;
    let response = http
        .execute(reroute(request))
        .await
        .map_err(reqwest_error)?;
    let status = response.status();
    if status.is_success() || status.as_u16() == 400 {
        return Ok(());
    }
    Err(FsError::Protocol(format!(
        "revoking the token: HTTP {status}"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancelling_ends_the_wait_for_the_browser() {
        let server = ServerId::new("gd-cancel").unwrap();
        let waiting = PendingSignIn::register(&server);
        cancel_sign_in(&server);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let result = wait_for_browser(&listener, "s", &waiting.cancel).await;
        assert!(matches!(result, Err(FsError::Auth(t)) if t == "sign-in cancelled"));
    }

    #[test]
    fn a_finished_sign_in_is_forgotten() {
        let server = ServerId::new("gd-forget").unwrap();
        let waiting = PendingSignIn::register(&server);
        assert!(pending().contains_key("gd-forget"));
        drop(waiting);
        assert!(!pending().contains_key("gd-forget"));
        cancel_sign_in(&server);
    }

    #[test]
    fn a_browser_that_does_not_open_is_not_fatal() {
        let mut asked = String::new();
        open_browser("https://example.invalid/auth?state=s", |url| {
            asked = url.to_owned();
            Err(io::Error::other("no browser"))
        });
        assert_eq!(asked, "https://example.invalid/auth?state=s");
    }
}
