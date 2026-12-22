//! Connecting and idle upkeep against a loopback stand-in for an FTP server without extensions.

mod server;

use super::*;
use crate::profile::{FtpSecurity, ServerConfig};
use crate::runtime::runtime;
use fx_core::ServerId;
use server::{Fake, start};
use std::io::Write;
use std::net::TcpListener;

const DROPS_NOOP: &[(&str, &str)] = &[("NOOP", "421 closing")];
const MLST: &[&str] = &["MLST type*;size*;"];

fn fake(features: &'static [&'static str], refuse: &'static [(&str, &str)]) -> Arc<Fake> {
    Arc::new(Fake {
        features,
        refuse,
        ..Fake::default()
    })
}

fn bare() -> u16 {
    start(&fake(&[], &[]))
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

fn connected(fake: &Arc<Fake>) -> Arc<dyn FileSystem> {
    connect(&plain(start(fake)), &Secrets::new(), runtime()).unwrap()
}

fn path(text: &str) -> RemotePath {
    RemotePath::new(text).unwrap()
}

fn connect_error(profile: &ServerProfile) -> FsError {
    connect(profile, &Secrets::new(), runtime())
        .err()
        .expect("the connection fails")
}

#[test]
fn a_server_without_extensions_connects_and_answers_the_root() {
    let fs = connected(&fake(&[], &[]));
    assert!(!fs.caps().ranged_read);
    assert_eq!(fs.stat(&RemotePath::root()).unwrap().kind, EntryKind::Dir);
    fs.keep_alive().unwrap();
}

#[test]
fn a_connection_in_use_counts_as_alive() {
    let server = fake(&[], &[]);
    let fs = filesystem(start(&server));
    let _lease = fs.lease().unwrap();
    fs.keep_alive().unwrap();
    assert_eq!(server.count("NOOP"), 0);
}

#[test]
fn a_lost_idle_connection_is_reported_until_reopened() {
    let fs = filesystem(start(&fake(&[], DROPS_NOOP)));
    assert!(fs.keep_alive().is_err());
    assert!(matches!(
        fs.keep_alive(),
        Err(FsError::Connection(t)) if t == "not connected"
    ));
}

#[test]
fn without_mlst_an_entry_is_found_by_listing_its_folder() {
    let server = fake(&[], &[("LIST /locked", "451 local error")]);
    server.add("/a", b"abc");
    let fs = connected(&server);
    assert_eq!(fs.stat(&path("/a")).unwrap().size, Some(3));
    assert!(matches!(fs.stat(&path("/b")), Err(FsError::NotFound)));
    assert!(matches!(
        fs.stat(&path("/locked/a")),
        Err(FsError::Protocol(_))
    ));
    assert_eq!(server.count("MLST"), 0);
}

#[test]
fn a_missing_parent_folder_means_the_entry_is_missing() {
    let fs = connected(&fake(&[], &[("LIST /gone", "550 No such directory")]));
    assert!(matches!(fs.stat(&path("/gone/a")), Err(FsError::NotFound)));
}

#[test]
fn an_announced_but_refused_mlst_and_mlsd_are_given_up_after_one_try() {
    let refused: &[(&str, &str)] = &[("MLST", "502 no"), ("MLSD", "502 no")];
    let server = fake(MLST, refused);
    server.add("/a", b"abc");
    let fs = connected(&server);
    for _ in 0..2 {
        assert_eq!(fs.stat(&path("/a")).unwrap().size, Some(3));
        assert_eq!(fs.list(&RemotePath::root()).unwrap().len(), 1);
    }
    assert_eq!((server.count("MLST"), server.count("MLSD")), (1, 1));
}

#[test]
fn other_mlst_and_mlsd_failures_are_errors_without_a_fallback() {
    let refused: &[(&str, &str)] = &[("MLST", "451 oops"), ("MLSD", "451 oops")];
    let server = fake(MLST, refused);
    let fs = connected(&server);
    assert!(matches!(fs.stat(&path("/a")), Err(FsError::Protocol(_))));
    assert!(matches!(
        fs.list(&RemotePath::root()),
        Err(FsError::Protocol(_))
    ));
    assert_eq!(server.count("LIST"), 0);
}

#[test]
fn a_committed_upload_replaces_its_temporary_file() {
    let server = fake(MLST, &[]);
    let fs = connected(&server);
    let mut writer = fs.create_new(&path("/new"), None).unwrap();
    writer.write_all(b"data").unwrap();
    writer.flush().unwrap();
    writer.commit().unwrap();
    assert_eq!(server.names(), ["/new"]);
    assert_eq!(server.files.lock().unwrap()["/new"], b"data");
}

#[test]
fn a_dropped_upload_is_deleted_over_a_fresh_connection() {
    let server = fake(MLST, &[]);
    let fs = connected(&server);
    let mut writer = fs.create_new(&path("/new"), None).unwrap();
    writer.write_all(b"half").unwrap();
    drop(writer);
    assert!(server.names().is_empty());
    assert_eq!((server.count("ABOR"), server.count("USER")), (1, 2));
}

/// Uploads `/new` while somebody else takes the name before the commit.
fn lose_the_race(server: &Arc<Fake>) {
    let fs = connected(server);
    let writer = fs.create_new(&path("/new"), None).unwrap();
    server.add("/new", b"theirs");
    assert!(matches!(writer.commit(), Err(FsError::AlreadyExists)));
    assert_eq!(server.files.lock().unwrap()["/new"], b"theirs");
}

#[test]
fn a_taken_target_at_commit_removes_the_upload_on_the_same_connection() {
    let server = fake(MLST, &[]);
    lose_the_race(&server);
    assert_eq!(server.names(), ["/new"]);
    assert_eq!(server.count("USER"), 1);
}

#[test]
fn a_temporary_file_that_cannot_be_removed_does_not_hide_the_commit_error() {
    let server = fake(MLST, &[("DELE", "550 Permission denied")]);
    lose_the_race(&server);
    assert_eq!(server.count("DELE"), 1);
    assert_eq!(server.names().len(), 2);
}

#[test]
fn a_server_that_cannot_rename_takes_no_more_uploads() {
    let server = fake(MLST, &[("RNFR", "502 no")]);
    let fs = connected(&server);
    let writer = fs.create_new(&path("/x"), None).unwrap();
    assert!(matches!(writer.commit(), Err(FsError::Unsupported)));
    assert!(!fs.caps().writable);
    let again = fs.create_new(&path("/y"), None);
    assert!(matches!(again, Err(FsError::Unsupported)));
    assert_eq!(server.count("STOR"), 1);
    assert!(server.names().is_empty());
}

#[test]
fn a_server_without_tls_never_gets_plain_text_instead() {
    let tls_only = |security| connect_error(&profile("127.0.0.1", bare(), security));
    let explicit = tls_only(FtpSecurity::Explicit);
    assert!(matches!(explicit, FsError::Tls(_)), "{explicit:?}");
    // The implicit handshake runs on the first read, so it may surface as a broken connection.
    let implicit = tls_only(FtpSecurity::Implicit);
    assert!(
        matches!(implicit, FsError::Tls(_) | FsError::Connection(_)),
        "{implicit:?}"
    );
}

/// Accepts and hangs up. A "closed" port is no substitute: it can be reused, and some hosts drop
/// the packets instead of refusing them.
fn hangs_up() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || listener.incoming().for_each(drop));
    port
}

#[test]
fn unresolvable_hosts_and_hung_up_connections_are_lost_connections() {
    // A NUL byte fails before any resolver is asked.
    let unresolvable = connect_error(&profile("no\0host", 21, FtpSecurity::Plain));
    assert!(
        matches!(&unresolvable, FsError::Connection(t) if t.starts_with("cannot resolve")),
        "{unresolvable:?}"
    );
    assert!(connect_error(&plain(hangs_up())).is_connection_lost());
}
