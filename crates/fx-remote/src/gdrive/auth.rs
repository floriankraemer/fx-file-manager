//! OAuth 2.0 plumbing: client construction, the transport oauth2 calls through, and access tokens.

use super::errors::reqwest_error;
use super::route::reroute;
use fx_core::{FsError, FsResult};
use oauth2::basic::{BasicClient, BasicErrorResponse, BasicErrorResponseType};
use oauth2::{
    AuthType, AuthUrl, ClientId, ClientSecret, EndpointNotSet, EndpointSet, HttpRequest,
    HttpResponse, RedirectUrl, RefreshToken, RequestTokenError, TokenResponse, TokenUrl,
};
use reqwest::Client;
use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

pub(super) const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub(super) const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub(super) const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
pub(super) const SCOPE: &str = "https://www.googleapis.com/auth/drive";

/// Refresh this long before the token expires, so a request never starts with a dying token.
const EXPIRY_MARGIN: Duration = Duration::from_secs(60);
const DEFAULT_LIFETIME: Duration = Duration::from_secs(3300);

pub(super) type OAuthClient =
    BasicClient<EndpointSet, EndpointNotSet, EndpointNotSet, EndpointNotSet, EndpointSet>;

/// Never printed or logged.
#[derive(Clone)]
pub(super) struct Credentials {
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
}

fn protocol(what: &str, e: impl std::fmt::Display) -> FsError {
    FsError::Protocol(format!("{what}: {e}"))
}

pub(super) fn oauth_client(
    client_id: &str,
    client_secret: &str,
    redirect: Option<&str>,
) -> FsResult<OAuthClient> {
    let client = BasicClient::new(ClientId::new(client_id.to_owned()))
        .set_client_secret(ClientSecret::new(client_secret.to_owned()))
        .set_auth_type(AuthType::RequestBody)
        .set_auth_uri(AuthUrl::new(AUTH_URL.to_owned()).map_err(|e| protocol("auth url", e))?)
        .set_token_uri(TokenUrl::new(TOKEN_URL.to_owned()).map_err(|e| protocol("token url", e))?);
    let Some(redirect) = redirect else {
        return Ok(client);
    };
    let redirect =
        RedirectUrl::new(redirect.to_owned()).map_err(|e| protocol("redirect url", e))?;
    Ok(client.set_redirect_uri(redirect))
}

type CallFuture = Pin<Box<dyn Future<Output = Result<HttpResponse, FsError>> + Send>>;

/// The HTTP client oauth2 calls through, so token requests share our TLS setup and error mapping.
pub(super) fn http_call(http: Client) -> impl Fn(HttpRequest) -> CallFuture {
    move |request| {
        let http = http.clone();
        Box::pin(async move { execute(&http, request).await })
    }
}

async fn execute(http: &Client, request: HttpRequest) -> Result<HttpResponse, FsError> {
    let request = reqwest::Request::try_from(request).map_err(reqwest_error)?;
    let response = http
        .execute(reroute(request))
        .await
        .map_err(reqwest_error)?;
    let (status, headers) = (response.status(), response.headers().clone());
    let body = response.bytes().await.map_err(reqwest_error)?.to_vec();
    let mut out = HttpResponse::new(body);
    *out.status_mut() = status;
    *out.headers_mut() = headers;
    Ok(out)
}

pub(super) fn token_error(e: RequestTokenError<FsError, BasicErrorResponse>) -> FsError {
    match e {
        RequestTokenError::ServerResponse(response) => rejected_by_google(&response),
        RequestTokenError::Request(inner) => inner,
        RequestTokenError::Parse(inner, _) => protocol("token response", inner),
        RequestTokenError::Other(detail) => FsError::Protocol(detail),
    }
}

fn rejected_by_google(response: &BasicErrorResponse) -> FsError {
    let detail = response
        .error_description()
        .cloned()
        .unwrap_or_else(|| response.error().to_string());
    match response.error() {
        BasicErrorResponseType::InvalidGrant
        | BasicErrorResponseType::InvalidClient
        | BasicErrorResponseType::UnauthorizedClient => FsError::Auth(detail),
        _ => FsError::Protocol(detail),
    }
}

struct Cached {
    token: String,
    expires: Instant,
}

impl Cached {
    fn is_fresh(&self) -> bool {
        self.expires > Instant::now() + EXPIRY_MARGIN
    }
}

/// Hands out access tokens and refreshes them from the refresh token when they run out.
pub(super) struct TokenSource {
    http: Client,
    credentials: Credentials,
    cached: Mutex<Option<Cached>>,
}

impl TokenSource {
    pub fn new(http: Client, credentials: Credentials) -> Self {
        Self {
            http,
            credentials,
            cached: Mutex::new(None),
        }
    }

    pub async fn access_token(&self) -> FsResult<String> {
        let mut cached = self.cached.lock().await;
        if let Some(current) = cached.as_ref().filter(|c| c.is_fresh()) {
            return Ok(current.token.clone());
        }
        let fresh = self.refresh().await?;
        let token = fresh.token.clone();
        *cached = Some(fresh);
        Ok(token)
    }

    /// Drops the cached token, after Drive refused it.
    pub async fn invalidate(&self) {
        *self.cached.lock().await = None;
    }

    async fn refresh(&self) -> FsResult<Cached> {
        let credentials = &self.credentials;
        let client = oauth_client(&credentials.client_id, &credentials.client_secret, None)?;
        let refresh_token = RefreshToken::new(credentials.refresh_token.clone());
        let response = client
            .exchange_refresh_token(&refresh_token)
            .request_async(&http_call(self.http.clone()))
            .await
            .map_err(token_error)?;
        let lifetime = response.expires_in().unwrap_or(DEFAULT_LIFETIME);
        Ok(Cached {
            token: response.access_token().secret().clone(),
            expires: Instant::now() + lifetime,
        })
    }
}
