//! Maps HTTP statuses, S3 error codes and transport failures onto [`FsError`].

use fx_core::FsError;
use std::error::Error;
use std::io;

/// The `<Code>` of an S3 error document.
pub(super) fn error_code(body: &str) -> Option<&str> {
    let start = body.find("<Code>")? + "<Code>".len();
    let len = body[start..].find("</Code>")?;
    Some(&body[start..start + len])
}

fn from_code(code: &str) -> Option<FsError> {
    let detail = || code.to_owned();
    Some(match code {
        "InvalidAccessKeyId"
        | "SignatureDoesNotMatch"
        | "ExpiredToken"
        | "InvalidToken"
        | "TokenRefreshRequired"
        | "AuthorizationHeaderMalformed"
        | "RequestTimeTooSkewed"
        | "InvalidSecurity" => FsError::Auth(detail()),
        "AccessDenied" | "AllAccessDisabled" | "AccountProblem" => FsError::PermissionDenied,
        "NoSuchKey" | "NotFound" => FsError::NotFound,
        "NoSuchBucket" => FsError::Protocol("the bucket does not exist".to_owned()),
        "PreconditionFailed" | "ConditionalRequestConflict" => FsError::AlreadyExists,
        "NotImplemented" => FsError::Unsupported,
        _ => return None,
    })
}

fn from_status_only(status: u16) -> FsError {
    match status {
        401 => FsError::Auth("the server rejected the credentials".to_owned()),
        403 => FsError::PermissionDenied,
        404 => FsError::NotFound,
        409 | 412 => FsError::AlreadyExists,
        501 => FsError::Unsupported,
        300..=399 => FsError::Protocol(
            "the server answered with a redirect, which is refused; check the region and endpoint"
                .to_owned(),
        ),
        429 | 503 => FsError::Protocol("the server is busy, try again later".to_owned()),
        _ => FsError::Protocol(format!("unexpected HTTP status {status}")),
    }
}

/// The error for a response that was not a success. A known S3 code wins over the bare status.
pub(super) fn from_status(status: u16, body: &str) -> FsError {
    error_code(body)
        .and_then(from_code)
        .unwrap_or_else(|| from_status_only(status))
}

/// Walks the source chain, because the useful words are usually in the innermost error.
fn chain_text(err: &(dyn Error + 'static)) -> String {
    let mut text = err.to_string();
    let mut source = err.source();
    while let Some(inner) = source {
        text.push_str(": ");
        text.push_str(&inner.to_string());
        source = inner.source();
    }
    text
}

pub(super) fn classify_transport(chain: &str, is_builder: bool) -> FsError {
    let lower = chain.to_lowercase();
    if lower.contains("certificate") || lower.contains("handshake") || lower.contains("tls") {
        return FsError::Tls(chain.to_owned());
    }
    if is_builder {
        return FsError::Protocol(chain.to_owned());
    }
    FsError::Connection(chain.to_owned())
}

/// The URL carries the request signature, so it is dropped from the message.
pub(super) fn from_transport(err: reqwest::Error) -> FsError {
    let err = err.without_url();
    classify_transport(&chain_text(&err), err.is_builder())
}

pub(super) fn to_io(err: FsError) -> io::Error {
    let kind = match &err {
        FsError::NotFound => io::ErrorKind::NotFound,
        FsError::PermissionDenied => io::ErrorKind::PermissionDenied,
        FsError::Connection(_) => io::ErrorKind::ConnectionReset,
        _ => io::ErrorKind::Other,
    };
    io::Error::new(kind, err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::label;

    #[test]
    fn the_error_code_is_read_from_the_document() {
        let body = "<Error><Code>NoSuchKey</Code><Message>m</Message></Error>";
        assert_eq!(error_code(body), Some("NoSuchKey"));
        assert_eq!(error_code("<Error></Error>"), None);
        assert_eq!(error_code("<Code>unterminated"), None);
        assert_eq!(error_code(""), None);
    }

    fn body(code: &str) -> String {
        format!("<Error><Code>{code}</Code></Error>")
    }

    fn status_label(status: u16, code: &str) -> &'static str {
        label(&from_status(status, &body(code)))
    }

    #[test]
    fn known_codes_win_over_the_status() {
        let cases = [
            ("InvalidAccessKeyId", "auth"),
            ("SignatureDoesNotMatch", "auth"),
            ("ExpiredToken", "auth"),
            ("RequestTimeTooSkewed", "auth"),
            ("AccessDenied", "denied"),
            ("AllAccessDisabled", "denied"),
            ("AccountProblem", "denied"),
            ("NoSuchKey", "not_found"),
            ("NotFound", "not_found"),
            ("PreconditionFailed", "exists"),
            ("ConditionalRequestConflict", "exists"),
            ("NotImplemented", "unsupported"),
            ("NoSuchBucket", "protocol"),
        ];
        for (code, expected) in cases {
            assert_eq!(status_label(500, code), expected, "{code}");
        }
    }

    #[test]
    fn a_missing_bucket_is_named() {
        assert!(
            matches!(from_status(404, &body("NoSuchBucket")), FsError::Protocol(t) if t.contains("bucket"))
        );
    }

    #[test]
    fn unknown_codes_fall_back_to_the_status() {
        let cases = [
            (401, "auth"),
            (403, "denied"),
            (404, "not_found"),
            (409, "exists"),
            (412, "exists"),
            (501, "unsupported"),
            (301, "protocol"),
            (429, "protocol"),
            (503, "protocol"),
            (418, "protocol"),
        ];
        for (status, expected) in cases {
            assert_eq!(label(&from_status(status, "not xml")), expected, "{status}");
        }
    }

    #[test]
    fn fallback_messages_name_the_cause() {
        let text = |status| from_status(status, "").to_string();
        assert!(text(301).contains("redirect"));
        assert!(text(429).contains("busy"));
        assert!(text(418).contains("418"));
    }

    #[test]
    fn transport_failures_are_classified_by_their_text() {
        assert!(matches!(
            classify_transport("invalid peer certificate", false),
            FsError::Tls(_)
        ));
        assert!(matches!(
            classify_transport("TLS handshake eof", false),
            FsError::Tls(_)
        ));
        assert!(matches!(
            classify_transport("bad url", true),
            FsError::Protocol(_)
        ));
        assert!(classify_transport("connection refused", false).is_connection_lost());
    }

    #[test]
    fn io_conversion_keeps_the_kind_readers_rely_on() {
        assert_eq!(to_io(FsError::NotFound).kind(), io::ErrorKind::NotFound);
        assert_eq!(
            to_io(FsError::PermissionDenied).kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            to_io(FsError::Connection("x".into())).kind(),
            io::ErrorKind::ConnectionReset
        );
        assert_eq!(to_io(FsError::Unsupported).kind(), io::ErrorKind::Other);
    }
}
