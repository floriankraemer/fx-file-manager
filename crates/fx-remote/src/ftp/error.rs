//! Protocol replies and socket errors as [`FsError`].

use fx_core::FsError;
use suppaftp::FtpError;

pub(super) fn from_ftp(error: FtpError) -> FsError {
    match error {
        FtpError::ConnectionError(e) => FsError::Connection(e.to_string()),
        FtpError::SecureError(detail) => FsError::Tls(detail),
        FtpError::UnexpectedResponse(reply) => {
            from_reply(reply.status.code(), &String::from_utf8_lossy(&reply.body))
        }
        FtpError::BadResponse => FsError::Protocol("malformed reply".to_owned()),
        other => FsError::Protocol(other.to_string()),
    }
}

/// A failed reply during login: whatever the code, the server did not accept the credentials.
pub(super) fn login_failure(error: FtpError) -> FsError {
    match from_ftp(error) {
        FsError::NotFound | FsError::PermissionDenied | FsError::Protocol(_) => {
            FsError::Auth("the server rejected the user name or password".to_owned())
        }
        other => other,
    }
}

/// A failure while negotiating TLS. The caller must not retry without it.
pub(super) fn tls_failure(error: FtpError) -> FsError {
    match error {
        FtpError::ConnectionError(e) => FsError::Connection(e.to_string()),
        FtpError::UnexpectedResponse(reply) => FsError::Tls(format!(
            "the server refused TLS: {}",
            String::from_utf8_lossy(&reply.body).trim()
        )),
        FtpError::SecureError(detail) => FsError::Tls(detail),
        other => FsError::Tls(other.to_string()),
    }
}

/// Maps a reply code. 550 is overloaded by servers, so its text decides.
pub(super) fn from_reply(code: u32, text: &str) -> FsError {
    let text = text.trim();
    match code {
        421 | 425 | 426 => FsError::Connection(text.to_owned()),
        430 | 530 | 532 | 331 | 332 => FsError::Auth(text.to_owned()),
        500 | 502 | 504 | 202 => FsError::Unsupported,
        550 => from_file_unavailable(text),
        553 => FsError::PermissionDenied,
        _ => FsError::Protocol(format!("{code} {text}")),
    }
}

fn from_file_unavailable(text: &str) -> FsError {
    let lower = text.to_ascii_lowercase();
    if lower.contains("exist") && !lower.contains("not exist") && !lower.contains("no such") {
        return FsError::AlreadyExists;
    }
    if lower.contains("not empty") {
        return FsError::Protocol(text.to_owned());
    }
    if lower.contains("permission") || lower.contains("denied") || lower.contains("not allowed") {
        return FsError::PermissionDenied;
    }
    FsError::NotFound
}
