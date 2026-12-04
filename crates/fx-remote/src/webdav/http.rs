//! One authenticated HTTP session: request sending, the blocking bridge and the mapping of failures to [`FsError`].

use super::endpoint::Endpoint;
use crate::runtime::RemoteRuntime;
use fx_core::{FsError, FsResult};
use reqwest::header::{CONTENT_LENGTH, IF_NONE_MATCH, LOCATION};
use reqwest::{Client, Method, Response, StatusCode, Url};
use std::error::Error as _;
use std::future::Future;
use tokio::runtime::Handle;

#[derive(Clone)]
pub(super) struct Credentials {
    pub user: String,
    pub password: String,
}

pub(super) struct Session {
    client: Client,
    pub endpoint: Endpoint,
    credentials: Option<Credentials>,
    runtime: &'static RemoteRuntime,
}

/// A request without a streamed body.
#[derive(Clone)]
pub(super) struct Call {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<&'static str>,
}

impl Call {
    pub fn new(method: &str, url: String) -> Self {
        Self {
            method: Method::from_bytes(method.as_bytes()).expect("WebDAV method names are valid tokens"),
            url,
            headers: Vec::new(),
            body: None,
        }
    }

    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    pub fn body(mut self, body: &'static str) -> Self {
        self.body = Some(body);
        self
    }
}

impl Session {
    pub fn new(
        client: Client,
        endpoint: Endpoint,
        credentials: Option<Credentials>,
        runtime: &'static RemoteRuntime,
    ) -> Self {
        Self {
            client,
            endpoint,
            credentials,
            runtime,
        }
    }

    /// Blocks on `future`. Also safe on a runtime worker thread, where it yields the worker instead of deadlocking.
    pub fn block<F: Future>(&self, future: F) -> F::Output {
        if Handle::try_current().is_err() {
            return self.runtime.block_on(future);
        }
        tokio::task::block_in_place(|| self.runtime.handle().block_on(future))
    }

    /// Sends `call` and returns the answer whatever its status; see [`ensure_success`].
    pub async fn send(&self, call: &Call) -> FsResult<Response> {
        let response = self.attempt(call).await?;
        let Some(url) = slash_redirect(response.url(), location(&response)) else {
            return Ok(response);
        };
        self.attempt(&Call {
            url,
            ..call.clone()
        })
        .await
    }

    /// Uploads `file` (`len` bytes) with `If-None-Match: *` so an existing resource is never replaced.
    pub async fn put_new(&self, url: &str, file: std::fs::File, len: u64) -> FsResult<Response> {
        let body = reqwest::Body::from(tokio::fs::File::from_std(file));
        let request = self
            .client
            .put(url)
            .header(CONTENT_LENGTH, len)
            .header(IF_NONE_MATCH, "*")
            .body(body);
        self.authorize(request).send().await.map_err(transport_error)
    }

    async fn attempt(&self, call: &Call) -> FsResult<Response> {
        let mut request = self.client.request(call.method.clone(), &call.url);
        for (name, value) in &call.headers {
            request = request.header(*name, value);
        }
        if let Some(body) = call.body {
            request = request.body(body);
        }
        self.authorize(request).send().await.map_err(transport_error)
    }

    fn authorize(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.credentials {
            Some(c) => request.basic_auth(&c.user, Some(&c.password)),
            None => request,
        }
    }
}

fn location(response: &Response) -> Option<&str> {
    response.headers().get(LOCATION)?.to_str().ok()
}

/// Servers such as Apache answer a collection requested without its trailing slash with a redirect to the slashed
/// address. That one redirect is the same resource, so it is followed; any other redirect is an error.
pub(super) fn slash_redirect(requested: &Url, location: Option<&str>) -> Option<String> {
    let target = requested.join(location?).ok()?;
    let mut expected = requested.clone();
    expected.set_path(&format!("{}/", requested.path()));
    (target == expected && !requested.path().ends_with('/')).then(|| target.to_string())
}

/// Passes 2xx answers (207 Multi-Status included) and turns everything else into an error.
pub(super) fn ensure_success(response: Response) -> FsResult<Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    Err(status_error(status, location(&response)))
}

pub(super) fn status_error(status: StatusCode, location: Option<&str>) -> FsError {
    match status.as_u16() {
        401 => FsError::Auth("the server rejected the user name or password".to_owned()),
        403 | 423 => FsError::PermissionDenied,
        404 | 409 | 410 => FsError::NotFound,
        412 => FsError::AlreadyExists,
        501 => FsError::Unsupported,
        300..=399 => FsError::Protocol(redirect_message(location)),
        507 => FsError::Protocol("the server has no space left".to_owned()),
        code => FsError::Protocol(format!("the server answered HTTP {code}")),
    }
}

fn redirect_message(location: Option<&str>) -> String {
    match location {
        Some(target) => format!("the server redirects to {target}; use that final address instead"),
        None => "the server redirects elsewhere; use its final address instead".to_owned(),
    }
}

pub(super) fn transport_error(error: reqwest::Error) -> FsError {
    if error.is_redirect() {
        return FsError::Protocol("too many redirects; use the final address instead".to_owned());
    }
    let detail = error_chain(&error);
    if error.is_builder() {
        return FsError::Protocol(detail);
    }
    if mentions_tls(&detail) {
        return FsError::Tls(detail);
    }
    FsError::Connection(detail)
}

fn error_chain(error: &reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

fn mentions_tls(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    ["certificate", "tls", "ssl", "handshake"]
        .iter()
        .any(|word| lower.contains(word))
}
