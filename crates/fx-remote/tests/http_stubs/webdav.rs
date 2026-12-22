//! The WebDAV provider against an in-memory server.

use crate::server::{Request, Response, Stub};
use fx_core::{ByteRange, FileSystem, FsError, RemotePath, RemoveMode, ServerId};
use fx_remote::{Secrets, ServerConfig, ServerProfile, WebDavPreset, connect};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

const BASE: &str = "/dav";

struct Dav {
    nodes: Mutex<BTreeMap<String, Option<Vec<u8>>>>,
    honor_range: bool,
    delete_status: u16,
    reject_credentials: bool,
}

impl Dav {
    fn new() -> Self {
        let mut nodes = BTreeMap::new();
        nodes.insert(BASE.to_owned(), None);
        Self {
            nodes: Mutex::new(nodes),
            honor_range: true,
            delete_status: 204,
            reject_credentials: false,
        }
    }

    fn with_file(self, path: &str, data: &[u8]) -> Self {
        self.nodes
            .lock()
            .unwrap()
            .insert(format!("{BASE}{path}"), Some(data.to_vec()));
        self
    }

    fn with_dir(self, path: &str) -> Self {
        self.nodes
            .lock()
            .unwrap()
            .insert(format!("{BASE}{path}"), None);
        self
    }

    fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.nodes
            .lock()
            .unwrap()
            .get(&format!("{BASE}{path}"))
            .cloned()
            .flatten()
    }

    fn handle(&self, request: &Request) -> Response {
        if self.reject_credentials {
            return Response::new(401);
        }
        let path = request.path().trim_end_matches('/').to_owned();
        match request.method.as_str() {
            "PROPFIND" => self.propfind(request, &path),
            "GET" => self.get(request, &path),
            "PUT" => self.put(request, &path),
            "MKCOL" => self.mkcol(&path),
            "MOVE" | "COPY" => self.transfer(request, &path),
            "DELETE" => self.delete(&path),
            _ => Response::new(405),
        }
    }

    fn propfind(&self, request: &Request, path: &str) -> Response {
        let nodes = self.nodes.lock().unwrap();
        if !nodes.contains_key(path) {
            return Response::new(404);
        }
        let deep = request.header("depth") == Some("1");
        let mut xml = String::from(r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:">"#);
        for (key, data) in nodes.iter().filter(|(key, _)| shows(key, path, deep)) {
            xml.push_str(&entry(key, data.as_deref()));
        }
        xml.push_str("</d:multistatus>");
        Response::new(207)
            .header("Content-Type", "application/xml")
            .body(xml)
    }

    fn get(&self, request: &Request, path: &str) -> Response {
        let Some(Some(data)) = self.nodes.lock().unwrap().get(path).cloned() else {
            return Response::new(404);
        };
        match request.header("range").filter(|_| self.honor_range) {
            Some(range) => partial(&data, range),
            None => Response::new(200).body(data),
        }
    }

    fn put(&self, request: &Request, path: &str) -> Response {
        let mut nodes = self.nodes.lock().unwrap();
        if request.header("if-none-match") == Some("*") && nodes.contains_key(path) {
            return Response::new(412);
        }
        nodes.insert(path.to_owned(), Some(request.body.clone()));
        Response::new(201)
    }

    fn mkcol(&self, path: &str) -> Response {
        let mut nodes = self.nodes.lock().unwrap();
        if nodes.contains_key(path) {
            return Response::new(405);
        }
        nodes.insert(path.to_owned(), None);
        Response::new(201)
    }

    fn transfer(&self, request: &Request, from: &str) -> Response {
        let destination = request.header("destination").unwrap_or_default();
        let target = destination
            .split_once("://")
            .map_or(destination, |(_, rest)| {
                &rest[rest.find('/').unwrap_or(0)..]
            });
        let target = target.trim_end_matches('/').to_owned();
        let mut nodes = self.nodes.lock().unwrap();
        if request.header("overwrite") == Some("F") && nodes.contains_key(&target) {
            return Response::new(412);
        }
        let moved: Vec<_> = nodes
            .iter()
            .filter(|(key, _)| *key == from || key.starts_with(&format!("{from}/")))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (key, data) in moved {
            if request.method == "MOVE" {
                nodes.remove(&key);
            }
            nodes.insert(format!("{target}{}", &key[from.len()..]), data);
        }
        Response::new(201)
    }

    fn delete(&self, path: &str) -> Response {
        let mut nodes = self.nodes.lock().unwrap();
        if !nodes.contains_key(path) {
            return Response::new(404);
        }
        nodes.retain(|key, _| key != path && !key.starts_with(&format!("{path}/")));
        Response::new(self.delete_status)
    }
}

fn shows(key: &str, folder: &str, deep: bool) -> bool {
    key == folder || (deep && key.rsplit_once('/').map(|(parent, _)| parent) == Some(folder))
}

fn entry(href: &str, data: Option<&[u8]>) -> String {
    let (kind, length, slash) = match data {
        Some(data) => (
            "<d:resourcetype/>",
            format!("<d:getcontentlength>{}</d:getcontentlength>", data.len()),
            "",
        ),
        None => (
            "<d:resourcetype><d:collection/></d:resourcetype>",
            String::new(),
            "/",
        ),
    };
    format!(
        "<d:response><d:href>{href}{slash}</d:href><d:propstat><d:prop>{kind}{length}</d:prop></d:propstat></d:response>"
    )
}

fn partial(data: &[u8], range: &str) -> Response {
    let spec = range.trim_start_matches("bytes=");
    let (start, end) = spec.split_once('-').unwrap_or((spec, ""));
    let start: usize = start.parse().unwrap_or(0);
    let end = end
        .parse::<usize>()
        .map_or(data.len(), |end| (end + 1).min(data.len()));
    Response::new(206).body(data[start.min(end)..end].to_vec())
}

fn start(dav: Dav) -> (Stub, Arc<dyn FileSystem>, Arc<Dav>) {
    let dav = Arc::new(dav);
    let shared = Arc::clone(&dav);
    let stub = Stub::start(move |request| shared.handle(request));
    let fs = connect_to(&stub).expect("connects");
    (stub, fs, dav)
}

fn connect_to(stub: &Stub) -> Result<Arc<dyn FileSystem>, FsError> {
    let profile = ServerProfile {
        id: ServerId::new("dav").unwrap(),
        name: "dav".to_owned(),
        color: None,
        icon: None,
        starting_folder: RemotePath::root(),
        config: ServerConfig::WebDav {
            preset: WebDavPreset::Generic,
            address: format!("{}{BASE}", stub.url()),
            user: String::new(),
            anonymous: true,
            root: String::new(),
        },
    };
    connect(&profile, &Secrets::new())
}

fn path(text: &str) -> RemotePath {
    RemotePath::new(text).unwrap()
}

fn read_all(fs: &dyn FileSystem, at: &str, range: ByteRange) -> Vec<u8> {
    let mut data = Vec::new();
    fs.open_read(&path(at), range)
        .expect("opens")
        .read_to_end(&mut data)
        .expect("reads");
    data
}

fn upload(fs: &dyn FileSystem, at: &str, data: &[u8]) -> Result<(), FsError> {
    let mut writer = fs.create_new(&path(at), None)?;
    writer.write_all(data)?;
    writer.commit()
}

#[test]
fn listing_shows_children_with_kind_and_size() {
    let (stub, fs, _) = start(
        Dav::new()
            .with_file("/a b.txt", b"hello")
            .with_dir("/sub")
            .with_file("/sub/deep", b"x"),
    );
    let listing = fs.list(&RemotePath::root()).unwrap();
    let mut shown: Vec<_> = listing
        .entries
        .iter()
        .map(|e| (listing.name(e).to_string_lossy().into_owned(), e.size))
        .collect();
    shown.sort();
    assert_eq!(
        shown,
        [("a b.txt".to_owned(), Some(5)), ("sub".to_owned(), None)]
    );
    let propfind = stub
        .requests()
        .into_iter()
        .rfind(|r| r.method == "PROPFIND")
        .unwrap();
    assert_eq!(
        (propfind.header("depth"), propfind.path()),
        (Some("1"), "/dav/")
    );
}

#[test]
fn stat_distinguishes_files_folders_and_missing_paths() {
    let (_, fs, _) = start(Dav::new().with_file("/f", b"abc").with_dir("/d"));
    assert_eq!(fs.stat(&path("/f")).unwrap().size, Some(3));
    assert_eq!(fs.stat(&path("/d")).unwrap().kind, fx_core::EntryKind::Dir);
    assert!(matches!(fs.stat(&path("/missing")), Err(FsError::NotFound)));
}

#[test]
fn listing_a_file_is_not_a_directory() {
    let (_, fs, _) = start(Dav::new().with_file("/f", b"abc"));
    assert!(
        matches!(fs.list(&path("/f")), Err(FsError::Io(e)) if e.kind() == std::io::ErrorKind::NotADirectory)
    );
}

#[test]
fn reads_whole_files_and_ranges() {
    let (_, fs, _) = start(Dav::new().with_file("/f", b"0123456789"));
    assert_eq!(read_all(&*fs, "/f", ByteRange::FULL), b"0123456789");
    assert_eq!(
        read_all(
            &*fs,
            "/f",
            ByteRange {
                start: 2,
                len: Some(3)
            }
        ),
        b"234"
    );
    assert_eq!(
        read_all(
            &*fs,
            "/f",
            ByteRange {
                start: 7,
                len: None
            }
        ),
        b"789"
    );
    assert_eq!(
        read_all(
            &*fs,
            "/f",
            ByteRange {
                start: 4,
                len: Some(0)
            }
        ),
        b""
    );
}

#[test]
fn a_server_that_ignores_range_still_yields_the_right_bytes() {
    let mut dav = Dav::new().with_file("/f", b"0123456789");
    dav.honor_range = false;
    let (_, fs, _) = start(dav);
    assert_eq!(
        read_all(
            &*fs,
            "/f",
            ByteRange {
                start: 2,
                len: Some(3)
            }
        ),
        b"234"
    );
    assert_eq!(
        read_all(
            &*fs,
            "/f",
            ByteRange {
                start: 7,
                len: None
            }
        ),
        b"789"
    );
}

#[test]
fn reading_a_missing_file_fails_with_not_found() {
    let (_, fs, _) = start(Dav::new());
    assert!(matches!(
        fs.open_read(&path("/nope"), ByteRange::FULL),
        Err(FsError::NotFound)
    ));
}

#[test]
fn a_committed_upload_arrives_with_a_precondition() {
    let (stub, fs, dav) = start(Dav::new());
    upload(&*fs, "/new.bin", b"payload").unwrap();
    assert_eq!(dav.file("/new.bin").unwrap(), b"payload");
    let put = stub
        .requests()
        .into_iter()
        .find(|r| r.method == "PUT")
        .unwrap();
    assert_eq!(put.header("if-none-match"), Some("*"));
    assert_eq!(put.header("content-length"), Some("7"));
}

#[test]
fn a_flushed_upload_is_still_sent_only_on_commit() {
    let (stub, fs, dav) = start(Dav::new());
    let mut writer = fs.create_new(&path("/f"), None).unwrap();
    writer.write_all(b"spooled").unwrap();
    writer.flush().unwrap();
    assert_eq!(stub.count("PUT"), 0);
    writer.commit().unwrap();
    assert_eq!(dav.file("/f").unwrap(), b"spooled");
}

#[test]
fn a_failing_existence_check_creates_nothing() {
    let stub = Stub::start(|request| match request.path() {
        "/dav/f" => Response::new(403),
        _ => Response::new(207).body(entry("/dav", None)),
    });
    let fs = connect_to(&stub).expect("connects");
    assert!(matches!(
        fs.create_new(&path("/f"), None),
        Err(FsError::PermissionDenied)
    ));
    assert_eq!(stub.count("PUT"), 0);
}

#[test]
fn an_empty_upload_creates_an_empty_file() {
    let (_, fs, dav) = start(Dav::new());
    upload(&*fs, "/empty", b"").unwrap();
    assert_eq!(dav.file("/empty").unwrap(), b"");
}

#[test]
fn a_dropped_writer_sends_nothing() {
    let (stub, fs, dav) = start(Dav::new());
    let mut writer = fs.create_new(&path("/x"), None).unwrap();
    writer.write_all(b"partial").unwrap();
    drop(writer);
    assert_eq!(stub.count("PUT"), 0);
    assert!(dav.file("/x").is_none());
}

#[test]
fn creating_over_an_existing_file_is_refused_before_any_upload() {
    let (stub, fs, _) = start(Dav::new().with_file("/f", b"old"));
    assert!(matches!(
        fs.create_new(&path("/f"), None),
        Err(FsError::AlreadyExists)
    ));
    assert_eq!(stub.count("PUT"), 0);
}

#[test]
fn a_file_created_meanwhile_is_never_overwritten() {
    let (_, fs, dav) = start(Dav::new());
    let mut writer = fs.create_new(&path("/race"), None).unwrap();
    writer.write_all(b"mine").unwrap();
    dav.nodes
        .lock()
        .unwrap()
        .insert(format!("{BASE}/race"), Some(b"theirs".to_vec()));
    assert!(matches!(writer.commit(), Err(FsError::AlreadyExists)));
    assert_eq!(dav.file("/race").unwrap(), b"theirs");
}

#[test]
fn create_new_works_from_inside_a_runtime_worker() {
    let (_, fs, dav) = start(Dav::new());
    let handle = fx_remote::runtime().handle();
    let task = handle.spawn(async move { upload(&*fs, "/from-worker", b"ok") });
    fx_remote::runtime().block_on(task).unwrap().unwrap();
    assert_eq!(dav.file("/from-worker").unwrap(), b"ok");
}

#[test]
fn mkdir_creates_a_collection_and_refuses_an_existing_one() {
    let (_, fs, dav) = start(Dav::new());
    fs.mkdir(&path("/made")).unwrap();
    assert!(
        dav.nodes
            .lock()
            .unwrap()
            .get("/dav/made")
            .is_some_and(Option::is_none)
    );
    assert!(matches!(
        fs.mkdir(&path("/made")),
        Err(FsError::AlreadyExists)
    ));
}

#[test]
fn rename_and_server_copy_never_overwrite() {
    let (stub, fs, dav) = start(Dav::new().with_file("/a", b"A").with_file("/taken", b"T"));
    fs.rename(&path("/a"), &path("/b")).unwrap();
    assert!(dav.file("/a").is_none() && dav.file("/b").is_some());
    fs.server_copy(&path("/b"), &path("/c")).unwrap();
    assert_eq!(
        (dav.file("/b").unwrap(), dav.file("/c").unwrap()),
        (b"A".to_vec(), b"A".to_vec())
    );
    assert!(matches!(
        fs.server_move(&path("/c"), &path("/taken")),
        Err(FsError::AlreadyExists)
    ));
    assert_eq!(dav.file("/taken").unwrap(), b"T");
    let moves: Vec<_> = stub
        .requests()
        .into_iter()
        .filter(|r| r.method != "PROPFIND")
        .collect();
    assert!(moves.iter().all(|r| r.header("overwrite") == Some("F")));
    assert_eq!(
        moves[0].header("destination"),
        Some(format!("{}/dav/b", stub.url()).as_str())
    );
}

#[test]
fn removing_a_tree_deletes_everything_below() {
    let (_, fs, dav) = start(
        Dav::new()
            .with_dir("/d")
            .with_file("/d/x", b"1")
            .with_dir("/d/e")
            .with_file("/d/e/y", b"2"),
    );
    fs.remove(&path("/d"), RemoveMode::Tree).unwrap();
    assert_eq!(dav.nodes.lock().unwrap().len(), 1);
}

#[test]
fn remove_modes_check_what_is_there_first() {
    let (stub, fs, dav) = start(
        Dav::new()
            .with_dir("/d")
            .with_file("/d/x", b"1")
            .with_file("/f", b"1")
            .with_dir("/empty"),
    );
    let kind = |e: FsError| match e {
        FsError::Io(e) => e.kind(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        kind(fs.remove(&path("/d"), RemoveMode::File).unwrap_err()),
        std::io::ErrorKind::IsADirectory
    );
    assert_eq!(
        kind(fs.remove(&path("/f"), RemoveMode::EmptyDir).unwrap_err()),
        std::io::ErrorKind::NotADirectory
    );
    assert_eq!(
        kind(fs.remove(&path("/d"), RemoveMode::EmptyDir).unwrap_err()),
        std::io::ErrorKind::DirectoryNotEmpty
    );
    assert_eq!(stub.count("DELETE"), 0);
    fs.remove(&path("/empty"), RemoveMode::EmptyDir).unwrap();
    fs.remove(&path("/f"), RemoveMode::File).unwrap();
    assert!(dav.file("/f").is_none());
}

#[test]
fn a_partial_delete_is_an_error() {
    let mut dav = Dav::new().with_dir("/d");
    dav.delete_status = 207;
    let (_, fs, _) = start(dav);
    assert!(matches!(
        fs.remove(&path("/d"), RemoveMode::Tree),
        Err(FsError::Protocol(_))
    ));
}

#[test]
fn rejected_credentials_fail_the_connection_with_an_auth_error() {
    let mut dav = Dav::new();
    dav.reject_credentials = true;
    let dav = Arc::new(dav);
    let stub = Stub::start(move |request| dav.handle(request));
    assert!(matches!(connect_to(&stub).err(), Some(FsError::Auth(_))));
}

#[test]
fn the_capabilities_advertise_server_side_operations() {
    let (_, fs, _) = start(Dav::new());
    let caps = fs.caps();
    assert!(
        caps.writable && caps.rename && caps.server_copy && caps.server_move && caps.ranged_read
    );
    assert_eq!(caps.max_streams, None);
}

#[test]
fn only_the_trailing_slash_redirect_is_followed() {
    let stub = Stub::start(|request| match (request.method.as_str(), request.path()) {
        ("PROPFIND", "/dav/") | ("PROPFIND", "/dav/folder/") => {
            Response::new(207).body(entry("/dav/folder", None))
        }
        ("PROPFIND", "/dav/folder") => Response::new(301).header("Location", "/dav/folder/"),
        ("PROPFIND", "/dav/moved") => {
            Response::new(301).header("Location", "https://elsewhere.example/dav/moved")
        }
        _ => Response::new(404),
    });
    let fs = connect_to(&stub).unwrap();
    assert_eq!(
        fs.stat(&path("/folder")).unwrap().kind,
        fx_core::EntryKind::Dir
    );
    let error = fs.stat(&path("/moved")).unwrap_err();
    assert!(
        matches!(&error, FsError::Protocol(text) if text.contains("elsewhere.example")),
        "{error:?}"
    );
    assert_eq!(
        stub.requests()
            .iter()
            .filter(|r| r.path() == "/dav/moved")
            .count(),
        1,
        "the foreign redirect was not followed"
    );
}

#[test]
fn basic_credentials_are_sent_when_configured() {
    let stub = Stub::start(|request| match request.header("authorization") {
        Some("Basic bWU6cHc=") => Response::new(207).body(entry("/dav", None)),
        _ => Response::new(401),
    });
    let profile = |user: &str| ServerProfile {
        id: ServerId::new("dav").unwrap(),
        name: "dav".to_owned(),
        color: None,
        icon: None,
        starting_folder: RemotePath::root(),
        config: ServerConfig::WebDav {
            preset: WebDavPreset::Generic,
            address: format!("{}{BASE}", stub.url()),
            user: user.to_owned(),
            anonymous: false,
            root: String::new(),
        },
    };
    assert!(connect(&profile("me"), &Secrets::new().with("password", "pw")).is_ok());
    assert!(matches!(
        connect(&profile("me"), &Secrets::new().with("password", "bad")).err(),
        Some(FsError::Auth(_))
    ));
}

#[test]
fn an_unreachable_server_is_a_lost_connection() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let profile = ServerProfile {
        id: ServerId::new("dav").unwrap(),
        name: "dav".to_owned(),
        color: None,
        icon: None,
        starting_folder: RemotePath::root(),
        config: ServerConfig::WebDav {
            preset: WebDavPreset::Generic,
            address: format!("http://127.0.0.1:{port}/dav"),
            user: String::new(),
            anonymous: true,
            root: String::new(),
        },
    };
    assert!(
        connect(&profile, &Secrets::new())
            .err()
            .is_some_and(|e| e.is_connection_lost())
    );
}
