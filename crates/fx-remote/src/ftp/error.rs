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
    let says_taken = lower.contains("exists") || lower.contains("already");
    if says_taken && !lower.contains("not exist") && !lower.contains("no such") {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::label;

    fn labels(codes: &[u32]) -> Vec<&'static str> {
        codes
            .iter()
            .map(|code| label(&from_reply(*code, "x")))
            .collect()
    }

    #[test]
    fn reply_codes_map_to_error_kinds() {
        assert_eq!(labels(&[421, 425, 426]), ["connection"; 3]);
        assert_eq!(labels(&[430, 530, 532, 331, 332]), ["auth"; 5]);
        assert_eq!(labels(&[500, 502, 504, 202]), ["unsupported"; 4]);
        assert_eq!(labels(&[553, 451, 200]), ["denied", "protocol", "protocol"]);
    }

    #[test]
    fn reply_text_is_trimmed() {
        assert!(matches!(from_reply(421, " closing "), FsError::Connection(t) if t == "closing"));
        assert!(matches!(from_reply(451, " oops "), FsError::Protocol(t) if t == "451 oops"));
    }

    #[test]
    fn code_550_is_decided_by_its_text() {
        let cases = [
            ("File exists", "exists"),
            ("Directory already exists", "exists"),
            ("File does not exist", "not_found"),
            ("Can't check for file existence", "not_found"),
            ("No such file or directory", "not_found"),
            ("Directory not empty", "protocol"),
            ("Permission denied", "denied"),
            ("Delete operation not allowed", "denied"),
            ("whatever", "not_found"),
        ];
        for (text, expected) in cases {
            assert_eq!(label(&from_reply(550, text)), expected, "{text}");
        }
    }

    fn reply(code: u32, body: &str) -> FtpError {
        FtpError::UnexpectedResponse(suppaftp::types::Response::new(
            suppaftp::Status::from(code),
            body.as_bytes().to_vec(),
        ))
    }

    #[test]
    fn library_errors_are_translated() {
        assert!(matches!(
            from_ftp(reply(550, "No such file")),
            FsError::NotFound
        ));
        assert!(
            matches!(from_ftp(FtpError::SecureError("bad".into())), FsError::Tls(t) if t == "bad")
        );
        assert!(matches!(
            from_ftp(FtpError::BadResponse),
            FsError::Protocol(_)
        ));
        let io = std::io::Error::from(std::io::ErrorKind::ConnectionRefused);
        assert!(from_ftp(FtpError::ConnectionError(io)).is_connection_lost());
    }

    #[test]
    fn a_failed_login_is_an_auth_error_whatever_the_reply() {
        for code in [550, 553, 451] {
            assert!(
                matches!(login_failure(reply(code, "x")), FsError::Auth(t) if t.contains("user name or password")),
                "{code}"
            );
        }
        assert!(
            matches!(login_failure(reply(530, "Login incorrect")), FsError::Auth(t) if t == "Login incorrect")
        );
    }

    #[test]
    fn a_login_over_a_dead_connection_stays_a_connection_error() {
        let io = std::io::Error::from(std::io::ErrorKind::TimedOut);
        assert!(login_failure(FtpError::ConnectionError(io)).is_connection_lost());
    }

    #[test]
    fn tls_failures_never_read_as_plain_errors() {
        let refused = tls_failure(reply(534, " no TLS "));
        assert!(
            matches!(&refused, FsError::Tls(t) if t == "the server refused TLS: no TLS"),
            "{refused:?}"
        );
        assert!(matches!(
            tls_failure(FtpError::BadResponse),
            FsError::Tls(_)
        ));
        assert!(matches!(
            tls_failure(FtpError::SecureError("x".into())),
            FsError::Tls(_)
        ));
    }
}
