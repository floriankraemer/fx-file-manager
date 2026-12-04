//! Maps what `ssh` and the SFTP server say onto [`FsError`].

use fx_core::FsError;
use openssh_sftp_client::Error as SftpError;
use openssh_sftp_client::error::SftpErrorKind;

const HOST_KEY_UNKNOWN: &str = "the server's host key is not known and your ssh configuration \
     asks to confirm it first; run ssh once from a terminal to accept it";
const HOST_KEY_CHANGED: &str = "the server's host key changed and ssh refused the connection; \
     if the change is expected, remove the old entry from ~/.ssh/known_hosts";

pub(super) fn map_sftp(error: SftpError) -> FsError {
    match error {
        SftpError::SftpError(kind, message) => map_status(kind, message.to_string()),
        SftpError::IOError(error) => error.into(),
        SftpError::UnsupportedExtension(_) => FsError::Unsupported,
        SftpError::UnsupportedSftpProtocol { .. }
        | SftpError::SftpServerHelloMsgTooLong { .. }
        | SftpError::FormatError(_)
        | SftpError::BufferTooLong(_)
        | SftpError::InvalidResponseId { .. }
        | SftpError::InvalidResponse(_)
        | SftpError::HandleTooLong => FsError::Protocol(error.to_string()),
        _ => FsError::Connection(error.to_string()),
    }
}

/// A generic `Failure` stays a [`FsError::Protocol`]: servers use it for "target exists" too,
/// so callers that know the situation refine it.
fn map_status(kind: SftpErrorKind, message: String) -> FsError {
    match kind {
        SftpErrorKind::NoSuchFile => FsError::NotFound,
        SftpErrorKind::PermDenied => FsError::PermissionDenied,
        SftpErrorKind::OpUnsupported => FsError::Unsupported,
        _ if message.is_empty() => FsError::Protocol(format!("{kind:?}")),
        _ => FsError::Protocol(message),
    }
}

/// `ssh` reports why it failed only as text on stderr.
pub(super) fn classify_ssh_text(text: &str) -> FsError {
    let lower = text.to_ascii_lowercase();
    let has = |needle: &str| lower.contains(needle);
    if has("host identification has changed") || has("offending") {
        return FsError::Auth(HOST_KEY_CHANGED.to_owned());
    }
    if has("host key verification failed") {
        return FsError::Auth(HOST_KEY_UNKNOWN.to_owned());
    }
    if has("permission denied") || has("too many authentication failures") {
        return FsError::Auth(text.trim().to_owned());
    }
    FsError::Connection(text.trim().to_owned())
}

/// Servers answer "already there" to create, mkdir and rename with a bare failure.
pub(super) fn is_generic_failure(error: &FsError) -> bool {
    matches!(error, FsError::Protocol(_))
}
