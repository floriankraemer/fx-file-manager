//! The loopback listener that receives Google's redirect after the browser sign-in.

use fx_core::{FsError, FsResult};
use oauth2::url::Url;
use std::collections::HashMap;
use std::io;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

const MAX_HEAD_BYTES: usize = 8192;
/// A browser that connects and then says nothing must not block the sign-in.
const READ_LIMIT: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Callback {
    Code(String),
    Denied(String),
    /// Favicon requests, port scanners, a redirect for another sign-in.
    Ignore,
}

/// Reads the request line of an HTTP request head. Only a request carrying our `state` counts.
pub(super) fn parse_request(head: &str, expected_state: &str) -> Callback {
    let Some(target) = head.lines().next().and_then(request_target) else {
        return Callback::Ignore;
    };
    let Ok(url) = Url::parse(&format!("http://127.0.0.1{target}")) else {
        return Callback::Ignore;
    };
    if url.path() != "/" {
        return Callback::Ignore;
    }
    let params: HashMap<String, String> = url.query_pairs().into_owned().collect();
    if params.get("state").map(String::as_str) != Some(expected_state) {
        return Callback::Ignore;
    }
    if let Some(error) = params.get("error") {
        return Callback::Denied(error.clone());
    }
    params
        .get("code")
        .map_or(Callback::Ignore, |code| Callback::Code(code.clone()))
}

fn request_target(line: &str) -> Option<&str> {
    let mut parts = line.split_whitespace();
    if parts.next() != Some("GET") {
        return None;
    }
    parts.next()
}

async fn read_head(stream: &mut TcpStream) -> io::Result<String> {
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    while head.len() < MAX_HEAD_BYTES && !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        head.extend_from_slice(&chunk[..n]);
    }
    Ok(String::from_utf8_lossy(&head).into_owned())
}

fn page(outcome: &Callback) -> (&'static str, &'static str) {
    match outcome {
        Callback::Code(_) => (
            "200 OK",
            "Signed in. You can close this tab and return to fx.",
        ),
        Callback::Denied(_) => (
            "200 OK",
            "Sign-in was cancelled. You can close this tab and return to fx.",
        ),
        Callback::Ignore => ("404 Not Found", "Not found."),
    }
}

async fn respond(stream: &mut TcpStream, outcome: &Callback) {
    let (status, text) = page(outcome);
    let body = format!("<!doctype html><meta charset=utf-8><title>fx</title><p>{text}</p>");
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// Serves requests until one carries the authorization code (or the user's refusal).
pub(super) async fn wait_for_code(listener: &TcpListener, state: &str) -> FsResult<String> {
    loop {
        let (mut stream, _) = listener.accept().await?;
        let Ok(Ok(head)) = timeout(READ_LIMIT, read_head(&mut stream)).await else {
            continue;
        };
        let outcome = parse_request(&head, state);
        respond(&mut stream, &outcome).await;
        match outcome {
            Callback::Code(code) => return Ok(code),
            Callback::Denied(reason) => return Err(FsError::Auth(reason)),
            Callback::Ignore => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(target: &str) -> String {
        format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
    }

    #[test]
    fn a_request_with_our_state_and_a_code_yields_the_code() {
        assert_eq!(
            parse_request(&head("/?state=s1&code=4%2Fabc"), "s1"),
            Callback::Code("4/abc".to_owned())
        );
    }

    #[test]
    fn a_refusal_is_reported() {
        assert_eq!(
            parse_request(&head("/?state=s1&error=access_denied"), "s1"),
            Callback::Denied("access_denied".to_owned())
        );
    }

    #[test]
    fn a_refusal_wins_over_a_code() {
        assert_eq!(
            parse_request(&head("/?state=s1&code=c&error=access_denied"), "s1"),
            Callback::Denied("access_denied".to_owned())
        );
    }

    #[test]
    fn requests_for_another_sign_in_are_ignored() {
        assert_eq!(
            parse_request(&head("/?state=other&code=c"), "s1"),
            Callback::Ignore
        );
        assert_eq!(parse_request(&head("/?code=c"), "s1"), Callback::Ignore);
    }

    #[test]
    fn noise_is_ignored() {
        for text in [
            head("/favicon.ico"),
            head("/?state=s1"),
            head("/other?state=s1&code=c"),
            "POST /?state=s1&code=c HTTP/1.1\r\n\r\n".to_owned(),
            String::new(),
            "GET".to_owned(),
            "\x00\x01".to_owned(),
        ] {
            assert_eq!(parse_request(&text, "s1"), Callback::Ignore, "{text:?}");
        }
    }

    async fn request(port: u16, target: &str) -> String {
        use tokio::io::AsyncReadExt;
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(head(target).as_bytes()).await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        answer
    }

    #[tokio::test]
    async fn the_listener_answers_noise_and_returns_the_code_of_the_real_redirect() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let waiting = tokio::spawn(async move { wait_for_code(&listener, "s1").await });
        assert!(
            request(port, "/favicon.ico")
                .await
                .starts_with("HTTP/1.1 404")
        );
        assert!(
            request(port, "/?state=s1&code=abc")
                .await
                .starts_with("HTTP/1.1 200")
        );
        assert_eq!(waiting.await.unwrap().unwrap(), "abc");
    }

    #[tokio::test]
    async fn the_listener_turns_a_refusal_into_an_auth_error() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let waiting = tokio::spawn(async move { wait_for_code(&listener, "s1").await });
        request(port, "/?state=s1&error=access_denied").await;
        assert!(matches!(waiting.await.unwrap(), Err(FsError::Auth(t)) if t == "access_denied"));
    }
}
