//! Connecting and idle upkeep against a loopback stand-in for an FTP server without extensions.

use super::*;
use crate::profile::{FtpSecurity, ServerConfig};
use crate::runtime::runtime;
use fx_core::ServerId;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

/// Answers until the client leaves; `NOOP` is refused as a closing connection when `drops` is set.
fn serve(stream: TcpStream, drops: bool) -> std::io::Result<()> {
    let mut out = stream.try_clone()?;
    out.write_all(b"220 hello\r\n")?;
    for line in BufReader::new(stream).lines() {
        let line = line?;
        let reply = match line.split(' ').next().unwrap_or_default() {
            "USER" => "331 password please",
            "PASS" => "230 in",
            "TYPE" => "200 ok",
            "PWD" => "257 \"/\"",
            "NOOP" if drops => "421 closing",
            "NOOP" => "200 ok",
            _ => "502 not implemented",
        };
        out.write_all(format!("{reply}\r\n").as_bytes())?;
    }
    Ok(())
}

fn server(drops: bool) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || serve(stream, drops));
        }
    });
    port
}

fn profile(host: &str, port: u16, security: FtpSecurity) -> ServerProfile {
    ServerProfile {
        id: ServerId::new("ftp-stub").unwrap(),
        name: "ftp".to_owned(),
        color: None,
        icon: None,
        starting_folder: RemotePath::root(),
        config: ServerConfig::Ftp {
            host: host.to_owned(),
            port: Some(port),
            security,
            user: String::new(),
            anonymous: true,
            root: String::new(),
        },
    }
}

fn plain(port: u16) -> ServerProfile {
    profile("127.0.0.1", port, FtpSecurity::Plain)
}

fn filesystem(port: u16) -> FtpFs {
    let dialer = Dialer::from_profile(&plain(port), &Secrets::new()).unwrap();
    let first = dialer.open().unwrap();
    FtpFs {
        dialer: Arc::new(dialer),
        gate: Gate::new(first),
        no_rename: Arc::new(AtomicBool::new(false)),
        ranged_read: false,
    }
}

fn connect_error(profile: &ServerProfile) -> FsError {
    connect(profile, &Secrets::new(), runtime())
        .err()
        .expect("the connection fails")
}

#[test]
fn a_server_without_extensions_connects_and_answers_the_root() {
    let fs = connect(&plain(server(false)), &Secrets::new(), runtime()).unwrap();
    assert!(!fs.caps().ranged_read);
    assert_eq!(fs.stat(&RemotePath::root()).unwrap().kind, EntryKind::Dir);
    fs.keep_alive().unwrap();
}

#[test]
fn a_connection_in_use_counts_as_alive() {
    let fs = filesystem(server(false));
    let _lease = fs.lease().unwrap();
    fs.keep_alive().unwrap();
}

#[test]
fn a_lost_idle_connection_is_reported_until_reopened() {
    let fs = filesystem(server(true));
    assert!(fs.keep_alive().is_err());
    assert!(matches!(
        fs.keep_alive(),
        Err(FsError::Connection(t)) if t == "not connected"
    ));
}

#[test]
fn a_server_that_cannot_rename_takes_no_uploads() {
    let fs = filesystem(server(false));
    fs.no_rename.store(true, Ordering::Relaxed);
    assert!(!fs.caps().writable);
    let created = fs.create_new(&RemotePath::new("/x").unwrap(), None);
    assert!(matches!(created, Err(FsError::Unsupported)));
}

#[test]
fn a_server_without_tls_never_gets_plain_text_instead() {
    let tls_only = |security| connect_error(&profile("127.0.0.1", server(false), security));
    let explicit = tls_only(FtpSecurity::Explicit);
    assert!(matches!(explicit, FsError::Tls(_)), "{explicit:?}");
    // The implicit handshake runs on the first read, so it may surface as a broken connection.
    let implicit = tls_only(FtpSecurity::Implicit);
    assert!(
        matches!(implicit, FsError::Tls(_) | FsError::Connection(_)),
        "{implicit:?}"
    );
}

#[test]
fn unknown_hosts_and_closed_ports_are_lost_connections() {
    assert!(connect_error(&profile("host.invalid", 21, FtpSecurity::Plain)).is_connection_lost());
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    assert!(connect_error(&plain(port)).is_connection_lost());
}
