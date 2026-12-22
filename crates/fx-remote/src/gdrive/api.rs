//! Authenticated Drive v3 requests with retry, token refresh and error mapping.

use super::auth::{Credentials, TokenSource};
use super::errors::{Failure, classify, reqwest_error};
use super::route::reroute;
use fx_core::{FsError, FsResult};
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Method, RequestBuilder, Response};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::time::Duration;

pub(super) const FILES_URL: &str = "https://www.googleapis.com/drive/v3/files";
pub(super) const DRIVES_URL: &str = "https://www.googleapis.com/drive/v3/drives";
pub(super) const ABOUT_URL: &str = "https://www.googleapis.com/drive/v3/about";
pub(super) const UPLOAD_URL: &str = "https://www.googleapis.com/upload/drive/v3/files";

const MAX_ATTEMPTS: u32 = 5;
const BACKOFF_BASE: Duration = Duration::from_millis(500);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Between two chunks of a body; a stalled transfer fails, a long one does not.
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const RESUMABLE_INCOMPLETE: u16 = 308;

/// Redirects are never followed: the bearer token must not leave Google.
pub(super) fn http_client() -> FsResult<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .user_agent(concat!("fx-explorer/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(reqwest_error)
}

pub(super) fn url_with(base: &str, params: &[(&str, &str)]) -> String {
    url::Url::parse_with_params(base, params)
        .map(String::from)
        .unwrap_or_else(|_| base.to_owned())
}

#[derive(Deserialize)]
struct About {
    user: AboutUser,
}

#[derive(Deserialize)]
struct AboutUser {
    #[serde(rename = "emailAddress")]
    email_address: String,
}

pub(super) struct Api {
    http: Client,
    tokens: TokenSource,
}

impl Api {
    pub fn new(http: Client, credentials: Credentials) -> Self {
        let tokens = TokenSource::new(http.clone(), credentials);
        Self { http, tokens }
    }

    pub async fn send(&self, build: impl Fn(&Client) -> RequestBuilder) -> FsResult<Response> {
        self.send_accepting(build, false).await
    }

    /// Like [`send`](Self::send), but a 308 answer ("send the rest") is a success.
    pub async fn send_resumable(
        &self,
        build: impl Fn(&Client) -> RequestBuilder,
    ) -> FsResult<Response> {
        self.send_accepting(build, true).await
    }

    async fn send_accepting(
        &self,
        build: impl Fn(&Client) -> RequestBuilder,
        accept_incomplete: bool,
    ) -> FsResult<Response> {
        let mut refreshed = false;
        for attempt in 0..MAX_ATTEMPTS {
            let token = self.tokens.access_token().await?;
            let request = build(&self.http)
                .bearer_auth(token)
                .build()
                .map_err(reqwest_error)?;
            let response = self
                .http
                .execute(reroute(request))
                .await
                .map_err(reqwest_error)?;
            let status = response.status().as_u16();
            if response.status().is_success()
                || (accept_incomplete && status == RESUMABLE_INCOMPLETE)
            {
                return Ok(response);
            }
            let body = response.text().await.unwrap_or_default();
            match classify(status, &body) {
                Failure::Fatal(e) => return Err(e),
                Failure::Unauthorized if refreshed => {
                    return Err(FsError::Auth("Google refused the access token".to_owned()));
                }
                Failure::Unauthorized => {
                    refreshed = true;
                    self.tokens.invalidate().await;
                }
                Failure::Transient => tokio::time::sleep(BACKOFF_BASE * 2u32.pow(attempt)).await,
            }
        }
        Err(FsError::Protocol(
            "Google Drive is rate limiting or unavailable".to_owned(),
        ))
    }

    pub async fn get<T: DeserializeOwned>(
        &self,
        base: &str,
        params: &[(&str, &str)],
    ) -> FsResult<T> {
        let url = url_with(base, params);
        let response = self.send(|http| http.get(&url)).await?;
        let bytes = response.bytes().await.map_err(reqwest_error)?;
        serde_json::from_slice(&bytes)
            .map_err(|e| FsError::Protocol(format!("unexpected Google Drive response: {e}")))
    }

    pub async fn send_json(
        &self,
        method: Method,
        url: &str,
        body: &serde_json::Value,
    ) -> FsResult<Response> {
        let body = body.to_string();
        self.send(|http| {
            http.request(method.clone(), url)
                .header(CONTENT_TYPE, "application/json; charset=UTF-8")
                .body(body.clone())
        })
        .await
    }

    pub async fn account_email(&self) -> FsResult<String> {
        let about: About = self
            .get(ABOUT_URL, &[("fields", "user(emailAddress)")])
            .await?;
        Ok(about.user.email_address)
    }
}
