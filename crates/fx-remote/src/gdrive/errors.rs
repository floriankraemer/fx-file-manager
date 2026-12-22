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

#[cfg(test)]
mod tests {
    use super::*;

    fn body(reason: &str, message: &str) -> String {
        format!(r#"{{"error":{{"message":"{message}","errors":[{{"reason":"{reason}"}}]}}}}"#)
    }

    fn fatal(failure: Failure) -> FsError {
        match failure {
            Failure::Fatal(error) => error,
            Failure::Unauthorized => panic!("unauthorized"),
            Failure::Transient => panic!("transient"),
        }
    }

    #[test]
    fn a_refused_token_asks_for_a_refresh() {
        assert!(matches!(classify(401, ""), Failure::Unauthorized));
    }

    #[test]
    fn rate_limits_and_server_trouble_are_transient() {
        for status in [429, 500, 502, 503, 504] {
            assert!(
                matches!(classify(status, ""), Failure::Transient),
                "{status}"
            );
        }
        for reason in [
            "rateLimitExceeded",
            "userRateLimitExceeded",
            "sharingRateLimitExceeded",
        ] {
            assert!(
                matches!(
                    classify(403, &body(reason, "slow down")),
                    Failure::Transient
                ),
                "{reason}"
            );
        }
    }

    #[test]
    fn missing_and_conflicting_items() {
        assert!(matches!(fatal(classify(404, "")), FsError::NotFound));
        assert!(matches!(fatal(classify(409, "")), FsError::AlreadyExists));
    }

    #[test]
    fn forbidden_depends_on_the_reason() {
        assert!(
            matches!(fatal(classify(403, &body("storageQuotaExceeded", "m"))), FsError::Protocol(t) if t.contains("full"))
        );
        assert!(
            matches!(fatal(classify(403, &body("authError", "bad scope"))), FsError::Auth(t) if t == "bad scope")
        );
        assert!(matches!(
            fatal(classify(403, &body("insufficientPermissions", "no"))),
            FsError::Auth(_)
        ));
        assert!(matches!(
            fatal(classify(403, &body("forbidden", "no"))),
            FsError::PermissionDenied
        ));
        assert!(matches!(
            fatal(classify(403, "not json")),
            FsError::PermissionDenied
        ));
    }

    #[test]
    fn other_statuses_carry_the_servers_message() {
        assert!(
            matches!(fatal(classify(400, &body("badRequest", "bad field"))), FsError::Protocol(t) if t == "HTTP 400: bad field")
        );
        assert!(matches!(fatal(classify(418, "{}")), FsError::Protocol(t) if t == "HTTP 418: "));
    }

    #[test]
    fn tls_text_is_recognised() {
        assert!(looks_like_tls("invalid peer certificate: Expired"));
        assert!(looks_like_tls("TLS handshake failed"));
        assert!(!looks_like_tls("dns error"));
    }

    #[test]
    fn io_conversion_keeps_lost_connections_recognisable() {
        assert_eq!(
            fs_to_io(FsError::Connection("x".into())).kind(),
            io::ErrorKind::ConnectionReset
        );
        assert_eq!(
            fs_to_io(FsError::Io(io::Error::from(io::ErrorKind::BrokenPipe))).kind(),
            io::ErrorKind::BrokenPipe
        );
        assert_eq!(fs_to_io(FsError::NotFound).kind(), io::ErrorKind::Other);
    }

    #[test]
    fn a_request_that_cannot_be_built_is_a_protocol_error() {
        let http = reqwest::Client::new();
        let error = http.get("not a url").build().unwrap_err();
        assert!(matches!(reqwest_error(error), FsError::Protocol(_)));
    }

    #[tokio::test]
    async fn a_dropped_connection_is_a_lost_connection_with_its_causes() {
        // A server that hangs up, as a "closed" port can be reused or silently drop packets.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || listener.incoming().for_each(drop));
        let error = reqwest::Client::new().get(url).send().await.unwrap_err();
        let top = error.to_string();
        assert!(matches!(
            reqwest_error(error),
            FsError::Connection(chain) if chain.starts_with(&top) && chain.len() > top.len()
        ));
    }
}
