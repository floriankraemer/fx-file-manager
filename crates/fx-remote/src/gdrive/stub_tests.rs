//! The whole provider against a loopback stand-in for Google's token and Drive endpoints.

#[path = "../../tests/http_stubs/server.rs"]
mod server;

use super::route::point_at;
use super::signin::sign_in_with;
use super::{SignedIn, connect, revoke_sign_in};
use crate::profile::{ServerConfig, ServerProfile};
use crate::runtime::runtime;
use crate::secrets::Secrets;
use fx_core::{
    ByteRange, EntryKind, FileSystem, FsError, FsResult, RemotePath, RemoveMode, ServerId,
};
use serde_json::{Value, json};
use server::{Response, Stub};
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const FOLDER: &str = "application/vnd.google-apps.folder";
const UPLOAD_LOCATION: &str = "https://www.googleapis.com/upload/drive/v3/files?upload_id=u";
/// A length whose chunks the stub never confirms.
const STALLING_LEN: u64 = 7;

fn start(special: impl Fn(&server::Request) -> Option<Response> + Send + Sync + 'static) -> Stub {
    let stub = Stub::start(move |r| special(r).unwrap_or_else(|| google(r)));
    let port = stub.url().rsplit(':').next().and_then(|p| p.parse().ok());
    point_at(port.expect("the stub URL ends in its port"));
    stub
}

fn answer(body: Value) -> Response {
    Response::new(200)
        .header("Content-Type", "application/json")
        .body(body.to_string())
}

fn item(id: &str, name: &str, mime: &str) -> Value {
    json!({ "id": id, "name": name, "mimeType": mime, "size": "5", "parents": ["R"] })
}

fn my_drive(second_page: bool) -> Value {
    if !second_page {
        let files = [
            item("d1", "docs", FOLDER),
            item("d2", "full", FOLDER),
            item("f1", "a.txt", "text/plain"),
            item("f2", "b.bin", "text/plain"),
        ];
        return json!({ "files": files, "nextPageToken": "p2" });
    }
    let mut link = item("s1", "link", "application/vnd.google-apps.shortcut");
    link["shortcutDetails"] = json!({ "targetId": "t1", "targetMimeType": "text/plain" });
    let files = [
        item("g1", "Plan", "application/vnd.google-apps.document"),
        item("o1", "Survey", "application/vnd.google-apps.form"),
        link,
    ];
    json!({ "files": files })
}

fn file_list(r: &server::Request) -> Value {
    let query = r.param("q").unwrap_or_default();
    if query.starts_with("'root'") {
        return my_drive(r.has_param("pageToken"));
    }
    if query.starts_with("sharedWithMe") {
        return json!({ "files": [{ "id": "w1", "name": "gift.txt", "mimeType": "text/plain" }] });
    }
    if query.starts_with("'d2'") {
        return json!({ "files": [item("n1", "inner", "text/plain")] });
    }
    json!({ "files": [] })
}

fn drive_list(r: &server::Request) -> Value {
    if r.has_param("pageToken") {
        return json!({ "drives": [{ "id": "D2", "name": "Ops" }] });
    }
    json!({ "drives": [{ "id": "D1", "name": "Team" }], "nextPageToken": "q" })
}

fn content(r: &server::Request) -> Response {
    match r.path() {
        "/drive/v3/files/f1" if r.header("range") == Some("bytes=1-3") => {
            Response::new(206).body("ell")
        }
        "/drive/v3/files/f2" => Response::new(200).body("world"),
        _ => Response::new(200).body("hello"),
    }
}

fn get(r: &server::Request) -> Response {
    if r.param("alt").as_deref() == Some("media") {
        return content(r);
    }
    match r.path() {
        "/drive/v3/about" => answer(json!({ "user": { "emailAddress": "me@example.com" } })),
        "/drive/v3/files" => answer(file_list(r)),
        "/drive/v3/drives" => answer(drive_list(r)),
        "/drive/v3/files/root" => answer(json!({ "id": "R" })),
        "/drive/v3/files/t1" => {
            answer(json!({ "size": "9", "modifiedTime": "2024-01-01T00:00:00Z" }))
        }
        "/drive/v3/files/g1/export" => Response::new(200).body("exported"),
        _ => Response::new(404),
    }
}

fn put_chunk(r: &server::Request) -> Response {
    let range = r.header("content-range").unwrap_or_default();
    let (span, total) = range
        .trim_start_matches("bytes ")
        .split_once('/')
        .unwrap_or_default();
    let end = span.split_once('-').map_or("", |(_, end)| end);
    let (end, total): (u64, u64) = (end.parse().unwrap_or(0), total.parse().unwrap_or(0));
    if total == STALLING_LEN {
        return Response::new(308);
    }
    if end + 1 < total {
        return Response::new(308).header("Range", &format!("bytes=0-{end}"));
    }
    answer(json!({ "id": "new" }))
}

fn google(r: &server::Request) -> Response {
    match (r.method.as_str(), r.path()) {
        ("POST", "/token") => {
            answer(json!({ "access_token": "at", "token_type": "Bearer", "expires_in": 3600 }))
        }
        ("POST", "/upload/drive/v3/files") => {
            Response::new(200).header("Location", UPLOAD_LOCATION)
        }
        ("PUT", _) => put_chunk(r),
        ("GET", _) => get(r),
        _ => answer(json!({ "id": "x" })),
    }
}

fn profile(config: ServerConfig) -> ServerProfile {
    ServerProfile {
        id: ServerId::new("gd-test").unwrap(),
        name: "Drive".to_owned(),
        color: None,
        icon: None,
        starting_folder: RemotePath::root(),
        config,
    }
}

fn drive_config() -> ServerConfig {
    ServerConfig::GoogleDrive {
        account_email: "me@example.com".to_owned(),
        client_id: "cid".to_owned(),
    }
}

fn open() -> FsResult<Arc<dyn FileSystem>> {
    let secrets = Secrets::new()
        .with("client_secret", "cs")
        .with("refresh_token", "rt");
    connect(&profile(drive_config()), &secrets, runtime())
}

fn path(text: &str) -> RemotePath {
    RemotePath::new(text).unwrap()
}

fn names(fs: &dyn FileSystem, folder: &str) -> Vec<String> {
    let listing = fs.list(&path(folder)).unwrap();
    let mut names: Vec<String> = listing
        .entries
        .iter()
        .map(|e| listing.name(e).to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn read(fs: &dyn FileSystem, file: &str, start: u64, len: Option<u64>) -> String {
    let mut text = String::new();
    fs.open_read(&path(file), ByteRange { start, len })
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// Method, target and body of every request that changes something.
fn changes(stub: &Stub) -> Vec<(String, String, Value)> {
    stub.requests()
        .into_iter()
        .filter(|r| r.method != "GET" && r.path() != "/token")
        .map(|r| {
            let body = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
            (r.method, r.target, body)
        })
        .collect()
}

fn io_kind(result: FsResult<()>) -> io::ErrorKind {
    match result {
        Err(FsError::Io(e)) => e.kind(),
        other => panic!("not an io error: {other:?}"),
    }
}

/// Plays the browser: follows the sign-in page straight back to the loopback redirect.
fn consent(page: &str) {
    let page = url::Url::parse(page).unwrap();
    let param = |name: &str| {
        let found = page.query_pairs().find(|(key, _)| key == name);
        found.expect("the parameter is set").1.into_owned()
    };
    let redirect = url::Url::parse(&param("redirect_uri")).unwrap();
    let port = redirect.port().unwrap();
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let head = format!("GET /?state={}&code=c HTTP/1.1\r\n\r\n", param("state"));
    stream.write_all(head.as_bytes()).unwrap();
}

/// Pending sign-ins are process-wide and keyed by server, so each test brings its own id.
fn sign_in_against_stub(id: &str) -> FsResult<SignedIn> {
    let server = ServerId::new(id).unwrap();
    sign_in_with(&server, "cid", "cs", consent)
}

#[test]
fn signing_in_yields_the_account_and_the_refresh_token() {
    let _stub = start(|r| {
        let token = json!({ "access_token": "at", "token_type": "Bearer", "refresh_token": "rt" });
        (r.method == "POST" && r.path() == "/token").then(|| answer(token))
    });
    let signed = sign_in_against_stub("gd-sign-in").unwrap();
    assert_eq!(
        (signed.email.as_str(), signed.refresh_token.as_str()),
        ("me@example.com", "rt")
    );
}

#[test]
fn signing_in_without_a_refresh_token_fails() {
    let _stub = start(|_| None);
    assert!(matches!(
        sign_in_against_stub("gd-sign-in-without-token").err(),
        Some(FsError::Auth(t)) if t.contains("refresh token")
    ));
}

#[test]
fn connecting_needs_a_drive_profile_and_a_client_secret() {
    let ssh = profile(ServerConfig::Ssh {
        host_or_alias: "h".to_owned(),
        port: None,
    });
    assert!(matches!(
        connect(&ssh, &Secrets::new(), runtime()).err(),
        Some(FsError::Unsupported)
    ));
    let blank = Secrets::new().with("client_secret", "");
    assert!(matches!(
        connect(&profile(drive_config()), &blank, runtime()).err(),
        Some(FsError::Auth(t)) if t.contains("client_secret")
    ));
    assert!(matches!(
        super::refresh_token_for(&profile(drive_config()), "cid", &Secrets::new()),
        Err(FsError::Auth(_))
    ));
}

#[test]
fn folders_list_across_pages_with_the_virtual_roots() {
    let stub = start(|_| None);
    let fs = open().unwrap();
    assert!(fs.caps().writable && fs.caps().trash);
    fs.keep_alive().unwrap();
    assert_eq!(
        names(&*fs, "/"),
        ["My Drive", "Shared drives", "Shared with me"]
    );
    assert_eq!(
        names(&*fs, "/My Drive"),
        [
            "Plan.docx",
            "Survey",
            "a.txt",
            "b.bin",
            "docs",
            "full",
            "link"
        ]
    );
    assert_eq!(names(&*fs, "/Shared drives"), ["Ops", "Team"]);
    assert_eq!(names(&*fs, "/Shared with me"), ["gift.txt"]);
    assert_eq!(
        io_kind(fs.list(&path("/My Drive/a.txt")).map(drop)),
        io::ErrorKind::NotADirectory
    );
    let token_requests = stub
        .requests()
        .iter()
        .filter(|r| r.path() == "/token")
        .count();
    assert_eq!(token_requests, 1, "the access token is cached");
}

#[test]
fn stat_follows_file_shortcuts_to_their_target() {
    let _stub = start(|_| None);
    let fs = open().unwrap();
    let file = fs.stat(&path("/My Drive/a.txt")).unwrap();
    assert_eq!((file.kind, file.size), (EntryKind::File, Some(5)));
    let link = fs.stat(&path("/My Drive/link")).unwrap();
    assert_eq!(link.size, Some(9));
    assert!(link.modified.is_some());
    for missing in ["/My Drive/none", "/My Drive/a.txt/under"] {
        assert!(
            matches!(fs.stat(&path(missing)), Err(FsError::NotFound)),
            "{missing}"
        );
    }
}

#[test]
fn reads_honour_ranges_whether_or_not_drive_does() {
    let stub = start(|_| None);
    let fs = open().unwrap();
    assert_eq!(read(&*fs, "/My Drive/a.txt", 0, None), "hello");
    assert_eq!(read(&*fs, "/My Drive/a.txt", 1, Some(3)), "ell");
    assert_eq!(read(&*fs, "/My Drive/b.bin", 1, Some(3)), "orl");
    assert_eq!(read(&*fs, "/My Drive/Plan.docx", 2, None), "ported");
    let before = stub.requests().len();
    assert_eq!(read(&*fs, "/My Drive/a.txt", 0, Some(0)), "");
    assert_eq!(stub.requests().len(), before);
}

#[test]
fn folders_and_forms_cannot_be_read() {
    let _stub = start(|_| None);
    let fs = open().unwrap();
    let open_read = |p: &str| fs.open_read(&path(p), ByteRange::FULL).err();
    assert!(matches!(
        open_read("/My Drive/docs"),
        Some(FsError::Io(e)) if e.kind() == io::ErrorKind::IsADirectory
    ));
    assert!(matches!(
        open_read("/My Drive/Survey"),
        Some(FsError::Unsupported)
    ));
}

#[test]
fn mkdir_creates_in_real_folders_only() {
    let stub = start(|_| None);
    let fs = open().unwrap();
    assert!(matches!(
        fs.mkdir(&path("/x")),
        Err(FsError::PermissionDenied)
    ));
    assert!(matches!(
        fs.mkdir(&path("/My Drive/docs")),
        Err(FsError::AlreadyExists)
    ));
    fs.mkdir(&path("/My Drive/new")).unwrap();
    let sent = changes(&stub);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "POST");
    assert_eq!(
        sent[0].2,
        json!({ "name": "new", "mimeType": FOLDER, "parents": ["R"] })
    );
}

#[test]
fn rename_patches_the_name_and_move_changes_the_parent() {
    let stub = start(|_| None);
    let fs = open().unwrap();
    fs.rename(&path("/My Drive/Plan.docx"), &path("/My Drive/Final.docx"))
        .unwrap();
    fs.server_move(&path("/My Drive/a.txt"), &path("/My Drive/docs/a.txt"))
        .unwrap();
    let sent = changes(&stub);
    assert!(sent[0].1.starts_with("/drive/v3/files/g1?"));
    assert!(!sent[0].1.contains("addParents"));
    assert_eq!(sent[0].2, json!({ "name": "Final" }));
    assert!(
        sent[1].1.contains("addParents=d1&removeParents=R"),
        "{}",
        sent[1].1
    );
}

#[test]
fn moves_across_drives_and_out_of_shared_with_me_are_refused() {
    let stub = start(|_| None);
    let fs = open().unwrap();
    for (from, to) in [
        ("/My Drive/a.txt", "/Shared drives/Team/a.txt"),
        ("/Shared with me/gift.txt", "/My Drive/gift.txt"),
    ] {
        assert!(
            matches!(fs.rename(&path(from), &path(to)), Err(FsError::Unsupported)),
            "{from}"
        );
    }
    assert!(matches!(
        fs.rename(&path("/My Drive"), &path("/Mine")),
        Err(FsError::PermissionDenied)
    ));
    assert!(changes(&stub).is_empty());
}

#[test]
fn remove_trashes_and_checks_the_mode() {
    let stub = start(|_| None);
    let fs = open().unwrap();
    let remove = |p: &str, mode| fs.remove(&path(p), mode);
    assert_eq!(
        io_kind(remove("/My Drive/docs", RemoveMode::File)),
        io::ErrorKind::IsADirectory
    );
    assert_eq!(
        io_kind(remove("/My Drive/a.txt", RemoveMode::EmptyDir)),
        io::ErrorKind::NotADirectory
    );
    assert_eq!(
        io_kind(remove("/My Drive/full", RemoveMode::EmptyDir)),
        io::ErrorKind::DirectoryNotEmpty
    );
    assert!(changes(&stub).is_empty());
    remove("/My Drive/docs", RemoveMode::EmptyDir).unwrap();
    let sent = changes(&stub);
    assert!(sent[0].1.starts_with("/drive/v3/files/d1?"));
    assert_eq!(sent[0].2, json!({ "trashed": true }));
}

#[test]
fn server_copy_copies_files_only() {
    let stub = start(|_| None);
    let fs = open().unwrap();
    assert!(matches!(
        fs.server_copy(&path("/My Drive/docs"), &path("/My Drive/copy")),
        Err(FsError::Unsupported)
    ));
    fs.server_copy(&path("/My Drive/a.txt"), &path("/My Drive/docs/c.txt"))
        .unwrap();
    let sent = changes(&stub);
    assert!(sent[0].1.starts_with("/drive/v3/files/f1/copy?"));
    assert_eq!(sent[0].2, json!({ "name": "c.txt", "parents": ["d1"] }));
}

fn upload(fs: &dyn FileSystem, name: &str, data: &[u8]) -> FsResult<()> {
    let mut writer = fs.create_new(&path(name), None)?;
    writer.write_all(data)?;
    writer.flush()?;
    writer.commit()
}

fn chunk_ranges(stub: &Stub) -> Vec<String> {
    stub.requests()
        .iter()
        .filter_map(|r| r.header("content-range").map(str::to_owned))
        .collect()
}

#[test]
fn an_empty_file_is_created_without_an_upload_session() {
    let stub = start(|_| None);
    let fs = open().unwrap();
    upload(&*fs, "/My Drive/empty", b"").unwrap();
    let sent = changes(&stub);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].1.starts_with("/drive/v3/files?"));
    assert_eq!(sent[0].2, json!({ "name": "empty", "parents": ["R"] }));
}

#[test]
fn big_files_upload_in_chunks() {
    let stub = start(|_| None);
    let fs = open().unwrap();
    let chunk = 8 * 1024 * 1024;
    upload(&*fs, "/My Drive/big", &vec![7; chunk + 3]).unwrap();
    assert_eq!(
        chunk_ranges(&stub),
        ["bytes 0-8388607/8388611", "bytes 8388608-8388610/8388611"]
    );
}

#[test]
fn an_upload_drive_never_confirms_is_given_up() {
    let stub = start(|_| None);
    let fs = open().unwrap();
    assert!(matches!(
        upload(&*fs, "/My Drive/stuck", b"1234567"),
        Err(FsError::Protocol(_))
    ));
    assert_eq!(chunk_ranges(&stub).len(), 6);
}

#[test]
fn a_foreign_upload_address_gets_no_data() {
    let stub = start(|r| {
        (r.path() == "/upload/drive/v3/files")
            .then(|| Response::new(200).header("Location", "https://evil.example/u"))
    });
    let fs = open().unwrap();
    assert!(matches!(
        upload(&*fs, "/My Drive/f", b"data"),
        Err(FsError::Protocol(_))
    ));
    assert_eq!(stub.count("PUT"), 0);
}

#[test]
fn writing_over_a_name_or_dropping_the_writer_sends_nothing() {
    let stub = start(|_| None);
    let fs = open().unwrap();
    assert!(matches!(
        fs.create_new(&path("/My Drive/a.txt"), None).err(),
        Some(FsError::AlreadyExists)
    ));
    drop(fs.create_new(&path("/My Drive/never"), None).unwrap());
    assert!(changes(&stub).is_empty());
}

#[test]
fn a_busy_drive_is_retried() {
    let failed = AtomicBool::new(false);
    let stub = start(move |r| {
        (r.path() == "/drive/v3/about" && !failed.swap(true, Ordering::SeqCst))
            .then(|| Response::new(503))
    });
    open().unwrap();
    let asked = stub
        .requests()
        .iter()
        .filter(|r| r.path() == "/drive/v3/about")
        .count();
    assert_eq!(asked, 2);
}

#[test]
fn a_refused_access_token_is_refreshed_once() {
    let stub = start(|r| (r.method == "GET").then(|| Response::new(401)));
    assert!(matches!(open().err(), Some(FsError::Auth(_))));
    assert_eq!(stub.count("POST"), 2);
    assert_eq!(stub.count("GET"), 2);
}

fn token_refusal(status: u16, body: &'static str) -> Option<FsError> {
    let _stub = start(move |r| {
        (r.path() == "/token").then(|| {
            Response::new(status)
                .header("Content-Type", "application/json")
                .body(body)
        })
    });
    open().err()
}

#[test]
fn token_errors_tell_a_dead_grant_from_a_broken_exchange() {
    assert!(matches!(
        token_refusal(400, r#"{"error":"invalid_grant","error_description":"gone"}"#),
        Some(FsError::Auth(t)) if t == "gone"
    ));
    assert!(matches!(
        token_refusal(400, r#"{"error":"invalid_scope"}"#),
        Some(FsError::Protocol(_))
    ));
    assert!(matches!(
        token_refusal(200, "not json"),
        Some(FsError::Protocol(_))
    ));
}

#[test]
fn an_unreadable_drive_answer_is_a_protocol_error() {
    let _stub =
        start(|r| (r.path() == "/drive/v3/about").then(|| Response::new(200).body("<html>")));
    assert!(matches!(open().err(), Some(FsError::Protocol(_))));
}

#[test]
fn revoking_accepts_an_already_dead_token() {
    for (status, revoked) in [(200, true), (400, true), (500, false)] {
        let stub = start(move |_| Some(Response::new(status)));
        assert_eq!(revoke_sign_in("r t").is_ok(), revoked, "{status}");
        assert_eq!(stub.requests()[0].body, b"token=r+t");
    }
}
