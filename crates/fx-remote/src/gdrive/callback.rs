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
