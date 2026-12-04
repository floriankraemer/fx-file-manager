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
        SftpError::SftpError(kind, message) => map_status(kind, message.get().0.to_owned()),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_host_key_is_an_auth_error_with_the_remedy() {
        for text in [
            "@@@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @@@",
            "Offending ECDSA key in /home/me/.ssh/known_hosts:3",
        ] {
            let error = classify_ssh_text(text);
            assert!(
                matches!(&error, FsError::Auth(message) if message.contains("known_hosts")),
                "{error:?}"
            );
        }
    }

    #[test]
    fn an_unknown_host_key_is_distinguished_from_a_changed_one() {
        let error = classify_ssh_text("Host key verification failed.\n");
        assert!(
            matches!(&error, FsError::Auth(message) if message.contains("not known")),
            "{error:?}"
        );
    }

    #[test]
    fn a_changed_key_wins_over_the_generic_verification_failure() {
        let error = classify_ssh_text("Offending key\nHost key verification failed.");
        assert!(
            matches!(&error, FsError::Auth(message) if message.contains("changed")),
            "{error:?}"
        );
    }

    #[test]
    fn refused_credentials_keep_the_server_text() {
        for text in [
            "me@box: Permission denied (publickey).\n",
            "Received disconnect: Too many authentication failures",
        ] {
            let error = classify_ssh_text(text);
            assert!(
                matches!(&error, FsError::Auth(message) if message == text.trim()),
                "{error:?}"
            );
        }
    }

    #[test]
    fn anything_else_is_a_connection_failure() {
        let error = classify_ssh_text("  ssh: connect to host box port 22: Connection refused\n");
        assert!(
            matches!(&error, FsError::Connection(m) if m == "ssh: connect to host box port 22: Connection refused"),
            "{error:?}"
        );
        assert!(error.is_connection_lost());
    }

    #[test]
    fn status_codes_map_to_file_errors() {
        let map = |kind| map_status(kind, String::new());
        assert!(matches!(map(SftpErrorKind::NoSuchFile), FsError::NotFound));
        assert!(matches!(
            map(SftpErrorKind::PermDenied),
            FsError::PermissionDenied
        ));
        assert!(matches!(
            map(SftpErrorKind::OpUnsupported),
            FsError::Unsupported
        ));
    }

    #[test]
    fn a_generic_failure_keeps_its_message_or_its_kind() {
        let with = map_status(SftpErrorKind::Failure, "File exists".to_owned());
        assert!(
            matches!(&with, FsError::Protocol(m) if m == "File exists"),
            "{with:?}"
        );
        let without = map_status(SftpErrorKind::Failure, String::new());
        assert!(
            matches!(&without, FsError::Protocol(m) if m == "Failure"),
            "{without:?}"
        );
    }

    #[test]
    fn io_and_extension_errors_are_translated() {
        let io = map_sftp(SftpError::IOError(std::io::Error::from(
            std::io::ErrorKind::BrokenPipe,
        )));
        assert!(
            matches!(io, FsError::Io(_) | FsError::Connection(_)),
            "{io:?}"
        );
        assert!(matches!(
            map_sftp(SftpError::UnsupportedExtension(&"fsync")),
            FsError::Unsupported
        ));
    }

    #[test]
    fn only_a_protocol_error_counts_as_a_generic_failure() {
        assert!(is_generic_failure(&FsError::Protocol("x".into())));
        for other in [
            FsError::NotFound,
            FsError::AlreadyExists,
            FsError::Connection("x".into()),
        ] {
            assert!(!is_generic_failure(&other));
        }
    }
}
