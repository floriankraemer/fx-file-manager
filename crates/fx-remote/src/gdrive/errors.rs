//! Maps HTTP statuses and transport failures onto [`FsError`].

use fx_core::FsError;
use serde::Deserialize;
use std::error::Error;
use std::io;

/// What to do about a failed Drive request.
pub(super) enum Failure {
    /// The access token was refused; refresh it once and retry.
    Unauthorized,
    /// Rate limit or server trouble; back off and retry.
    Transient,
    Fatal(FsError),
}

#[derive(Deserialize, Default)]
struct ErrorEnvelope {
    #[serde(default)]
    error: ErrorBody,
}

#[derive(Deserialize, Default)]
struct ErrorBody {
    #[serde(default)]
    message: String,
    #[serde(default)]
    errors: Vec<ErrorItem>,
}

#[derive(Deserialize)]
struct ErrorItem {
    #[serde(default)]
    reason: String,
}

fn error_detail(body: &str) -> (String, String) {
    let envelope: ErrorEnvelope = serde_json::from_str(body).unwrap_or_default();
    let reason = envelope
        .error
        .errors
        .into_iter()
        .next()
        .map(|item| item.reason)
        .unwrap_or_default();
    (reason, envelope.error.message)
}

pub(super) fn classify(status: u16, body: &str) -> Failure {
    let (reason, message) = error_detail(body);
    match status {
        401 => Failure::Unauthorized,
        403 => classify_forbidden(&reason, message),
        404 => Failure::Fatal(FsError::NotFound),
        409 => Failure::Fatal(FsError::AlreadyExists),
        429 | 500 | 502 | 503 | 504 => Failure::Transient,
        _ => Failure::Fatal(FsError::Protocol(format!("HTTP {status}: {message}"))),
    }
}

fn classify_forbidden(reason: &str, message: String) -> Failure {
    match reason {
        "rateLimitExceeded" | "userRateLimitExceeded" | "sharingRateLimitExceeded" => {
            Failure::Transient
        }
        "storageQuotaExceeded" => {
            Failure::Fatal(FsError::Protocol("Google Drive storage is full".to_owned()))
        }
        "authError" | "insufficientPermissions" => Failure::Fatal(FsError::Auth(message)),
        _ => Failure::Fatal(FsError::PermissionDenied),
    }
}

pub(super) fn reqwest_error(e: reqwest::Error) -> FsError {
    let chain = error_chain(&e);
    if looks_like_tls(&chain) {
        return FsError::Tls(chain);
    }
    if e.is_builder() {
        return FsError::Protocol(chain);
    }
    FsError::Connection(chain)
}

fn error_chain(e: &dyn Error) -> String {
    let mut parts = vec![e.to_string()];
    let mut source = e.source();
    while let Some(inner) = source {
        parts.push(inner.to_string());
        source = inner.source();
    }
    parts.join(": ")
}

fn looks_like_tls(chain: &str) -> bool {
    let lower = chain.to_lowercase();
    ["certificate", "handshake", "invalid peer", "tls"]
        .iter()
        .any(|marker| lower.contains(marker))
}

/// For readers, whose callers see `std::io` errors; keeps a lost connection recognizable.
pub(super) fn fs_to_io(e: FsError) -> io::Error {
    match e {
        FsError::Io(inner) => inner,
        FsError::Connection(detail) => io::Error::new(io::ErrorKind::ConnectionReset, detail),
        other => io::Error::other(other.to_string()),
    }
}
