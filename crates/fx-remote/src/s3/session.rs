//! One bucket reached through presigned requests, shared by every operation.

use super::errors::{from_status, from_transport};
use crate::runtime::RemoteRuntime;
use fx_core::FsResult;
use reqwest::{Client, RequestBuilder, Response};
use rusty_s3::{Bucket, Credentials, Method, S3Action};
use std::future::Future;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use tokio::runtime::Handle;

/// A request is signed right before it is sent, so this only has to outlive the connection set-up.
const SIGNATURE_LIFETIME: Duration = Duration::from_secs(3600);

pub(super) struct Session {
    rt: &'static RemoteRuntime,
    pub(super) http: Client,
    pub(super) bucket: Bucket,
    pub(super) creds: Credentials,
    pub(super) root: String,
    /// Cleared when the server turns out not to implement DeleteObjects.
    pub(super) multi_delete: AtomicBool,
}

fn method(method: Method) -> reqwest::Method {
    match method {
        Method::Head => reqwest::Method::HEAD,
        Method::Get => reqwest::Method::GET,
        Method::Post => reqwest::Method::POST,
        Method::Put => reqwest::Method::PUT,
        Method::Delete => reqwest::Method::DELETE,
    }
}

impl Session {
    pub(super) fn new(
        rt: &'static RemoteRuntime,
        http: Client,
        bucket: Bucket,
        creds: Credentials,
        root: String,
    ) -> Self {
        Self {
            rt,
            http,
            bucket,
            creds,
            root,
            multi_delete: AtomicBool::new(true),
        }
    }

    /// Blocks until `future` is done. Called from a runtime thread it moves to a helper thread,
    /// because a runtime cannot be entered twice on one thread.
    pub(super) fn block<T: Send>(&self, future: impl Future<Output = T> + Send) -> T {
        let rt = self.rt;
        if Handle::try_current().is_err() {
            return rt.block_on(future);
        }
        std::thread::scope(|scope| {
            scope
                .spawn(move || rt.block_on(future))
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        })
    }

    /// The request for a signed action. Headers set on the action must be sent by the caller too.
    pub(super) fn request<'a, A: S3Action<'a>>(&self, action: &A) -> RequestBuilder {
        self.http
            .request(method(A::METHOD), action.sign(SIGNATURE_LIFETIME))
    }

    /// Sends the request and turns every non-success answer into an error.
    pub(super) async fn send(&self, request: RequestBuilder) -> FsResult<Response> {
        let response = request.send().await.map_err(from_transport)?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let body = response.text().await.unwrap_or_default();
        Err(from_status(status.as_u16(), &body))
    }

    /// Like [`send`](Self::send), returning the body text.
    pub(super) async fn send_text(&self, request: RequestBuilder) -> FsResult<String> {
        let response = self.send(request).await?;
        response.text().await.map_err(from_transport)
    }
}
