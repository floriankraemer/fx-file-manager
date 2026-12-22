//! The S3 provider against an in-memory bucket.

use crate::server::{Request, Response, Stub, percent_decode};
use fx_core::{ByteRange, EntryKind, FileSystem, FsError, RemotePath, RemoveMode, ServerId};
use fx_remote::{S3Preset, Secrets, ServerConfig, ServerProfile, connect};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

const NAME: &str = "bkt";
const NS: &str = "http://s3.amazonaws.com/doc/2006-03-01/";

struct Bucket {
    objects: Mutex<BTreeMap<String, Vec<u8>>>,
    page_cap: usize,
    batch_delete: bool,
    ignore_range: bool,
    fail_copy_to: Option<String>,
}

impl Bucket {
    fn new() -> Self {
        Self {
            objects: Mutex::new(BTreeMap::new()),
            page_cap: 1000,
            batch_delete: true,
            ignore_range: false,
            fail_copy_to: None,
        }
    }

    fn with(self, key: &str, data: &[u8]) -> Self {
        self.objects
            .lock()
            .unwrap()
            .insert(key.to_owned(), data.to_vec());
        self
    }

    fn get_object(&self, key: &str) -> Option<Vec<u8>> {
        self.objects.lock().unwrap().get(key).cloned()
    }

    fn keys(&self) -> Vec<String> {
        self.objects.lock().unwrap().keys().cloned().collect()
    }

    fn handle(&self, request: &Request) -> Response {
        let Some(rest) = request.path().strip_prefix(&format!("/{NAME}")) else {
            return Response::new(404);
        };
        let key = percent_decode(rest.trim_start_matches('/'));
        match request.method.as_str() {
            "GET" if request.has_param("list-type") => self.list(request),
            "POST" if request.has_param("delete") => self.delete_batch(request),
            "HEAD" => self.head(&key),
            "GET" => self.get(request, &key),
            "PUT" if request.header("x-amz-copy-source").is_some() => self.copy(request, &key),
            "PUT" => self.put(request, &key),
            "DELETE" => self.delete(&key),
            _ => Response::new(405),
        }
    }

    fn list(&self, request: &Request) -> Response {
        let prefix = request.param("prefix").unwrap_or_default();
        let max = request
            .param("max-keys")
            .and_then(|m| m.parse().ok())
            .unwrap_or(1000)
            .min(self.page_cap);
        let token = request.param("continuation-token");
        let delimited = request.has_param("delimiter");
        let objects = self.objects.lock().unwrap();
        let mut page = Page::default();
        for (key, data) in objects
            .iter()
            .filter(|(key, _)| key.starts_with(&prefix) && after(key, token.as_deref()))
        {
            let rest = &key[prefix.len()..];
            let folder = delimited
                .then(|| rest.find('/'))
                .flatten()
                .map(|at| format!("{prefix}{}", &rest[..=at]));
            if page.is_full(max, folder.as_deref()) {
                page.truncated = true;
                break;
            }
            page.add(key, data.len(), folder);
        }
        Response::new(200)
            .header("Content-Type", "application/xml")
            .body(page.xml())
    }

    fn head(&self, key: &str) -> Response {
        match self.get_object(key) {
            Some(data) => Response::new(200)
                .header("Last-Modified", "Sun, 06 Nov 1994 08:49:37 GMT")
                .body(data),
            None => Response::new(404),
        }
    }

    fn get(&self, request: &Request, key: &str) -> Response {
        let Some(data) = self.get_object(key) else {
            return no_such_key();
        };
        match request.header("range").filter(|_| !self.ignore_range) {
            Some(range) => ranged(&data, range),
            None => Response::new(200).body(data),
        }
    }

    fn put(&self, request: &Request, key: &str) -> Response {
        let mut objects = self.objects.lock().unwrap();
        if request.header("if-none-match") == Some("*") && objects.contains_key(key) {
            return error(412, "PreconditionFailed");
        }
        objects.insert(key.to_owned(), request.body.clone());
        Response::new(200)
    }

    fn copy(&self, request: &Request, target: &str) -> Response {
        let source = percent_decode(request.header("x-amz-copy-source").unwrap_or_default());
        let source = source
            .strip_prefix(&format!("/{NAME}/"))
            .unwrap_or_default()
            .to_owned();
        if self.fail_copy_to.as_deref() == Some(target) {
            return error(500, "InternalError");
        }
        let mut objects = self.objects.lock().unwrap();
        let Some(data) = objects.get(&source).cloned() else {
            return no_such_key();
        };
        objects.insert(target.to_owned(), data);
        Response::new(200).body(format!(
            "<CopyObjectResult xmlns=\"{NS}\"><ETag>x</ETag></CopyObjectResult>"
        ))
    }

    fn delete(&self, key: &str) -> Response {
        self.objects.lock().unwrap().remove(key);
        Response::new(204)
    }

    fn delete_batch(&self, request: &Request) -> Response {
        if !self.batch_delete {
            return error(501, "NotImplemented");
        }
        let body = String::from_utf8_lossy(&request.body).into_owned();
        let mut objects = self.objects.lock().unwrap();
        for key in body
            .split("<Key>")
            .skip(1)
            .filter_map(|part| part.split("</Key>").next())
        {
            objects.remove(&key.replace("&amp;", "&"));
        }
        Response::new(200).body(format!("<DeleteResult xmlns=\"{NS}\"></DeleteResult>"))
    }
}

fn after(key: &str, token: Option<&str>) -> bool {
    token.is_none_or(|token| key > token && !(token.ends_with('/') && key.starts_with(token)))
}

#[derive(Default)]
struct Page {
    contents: Vec<(String, usize)>,
    prefixes: Vec<String>,
    truncated: bool,
}

impl Page {
    fn is_full(&self, max: usize, folder: Option<&str>) -> bool {
        let repeated = folder.is_some_and(|f| self.prefixes.last().map(String::as_str) == Some(f));
        !repeated && self.contents.len() + self.prefixes.len() >= max
    }

    fn add(&mut self, key: &str, size: usize, folder: Option<String>) {
        match folder {
            Some(folder) if self.prefixes.last() != Some(&folder) => self.prefixes.push(folder),
            Some(_) => {}
            None => self.contents.push((key.to_owned(), size)),
        }
    }

    fn last(&self) -> String {
        let key = self.contents.last().map(|(key, _)| key.clone());
        let folder = self.prefixes.last().cloned();
        key.into_iter().chain(folder).max().unwrap_or_default()
    }

    fn xml(&self) -> String {
        let mut xml = format!(
            "<ListBucketResult xmlns=\"{NS}\"><Name>{NAME}</Name><IsTruncated>{}</IsTruncated>",
            self.truncated
        );
        if self.truncated {
            xml.push_str(&format!(
                "<NextContinuationToken>{}</NextContinuationToken>",
                escape(&self.last())
            ));
        }
        for (key, size) in &self.contents {
            xml.push_str(&format!("<Contents><Key>{}</Key><LastModified>2009-10-12T17:50:30.000Z</LastModified><Size>{size}</Size></Contents>", escape(key)));
        }
        for prefix in &self.prefixes {
            xml.push_str(&format!(
                "<CommonPrefixes><Prefix>{}</Prefix></CommonPrefixes>",
                escape(prefix)
            ));
        }
        xml + "</ListBucketResult>"
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn error(status: u16, code: &str) -> Response {
    Response::new(status).body(format!("<Error><Code>{code}</Code></Error>"))
}

fn no_such_key() -> Response {
    error(404, "NoSuchKey")
}

fn ranged(data: &[u8], range: &str) -> Response {
    let spec = range.trim_start_matches("bytes=");
    let (start, end) = spec.split_once('-').unwrap_or((spec, ""));
    let start: usize = start.parse().unwrap_or(0);
    let end = end
        .parse::<usize>()
        .map_or(data.len(), |end| (end + 1).min(data.len()));
    Response::new(206).body(data[start.min(end)..end].to_vec())
}

fn profile(stub: &Stub, prefix: &str) -> ServerProfile {
    ServerProfile {
        id: ServerId::new("s3").unwrap(),
        name: "s3".to_owned(),
        color: None,
        icon: None,
        starting_folder: RemotePath::root(),
        config: ServerConfig::S3 {
            preset: S3Preset::MinIO,
            bucket: NAME.to_owned(),
            region: String::new(),
            endpoint: stub.url(),
            account_id: String::new(),
            access_key_id: "key".to_owned(),
            temporary: false,
            prefix: prefix.to_owned(),
        },
    }
}

fn secrets() -> Secrets {
    Secrets::new().with("secret_access_key", "secret")
}

fn start_with_prefix(bucket: Bucket, prefix: &str) -> (Stub, Arc<dyn FileSystem>, Arc<Bucket>) {
    let bucket = Arc::new(bucket);
    let shared = Arc::clone(&bucket);
    let stub = Stub::start(move |request| shared.handle(request));
    let fs = connect(&profile(&stub, prefix), &secrets()).expect("connects");
    (stub, fs, bucket)
}

fn start(bucket: Bucket) -> (Stub, Arc<dyn FileSystem>, Arc<Bucket>) {
    start_with_prefix(bucket, "")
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

fn names(fs: &dyn FileSystem, at: &str) -> Vec<(String, EntryKind)> {
    let listing = fs.list(&path(at)).unwrap();
    listing
        .entries
        .iter()
        .map(|e| (listing.name(e).to_string_lossy().into_owned(), e.kind))
        .collect()
}

fn five_under_d() -> Bucket {
    ["a", "b", "c", "d", "e"]
        .iter()
        .fold(Bucket::new(), |bucket, name| {
            bucket.with(&format!("d/{name}"), name.as_bytes())
        })
}

#[test]
fn listing_shows_folders_first_then_objects_with_metadata() {
    let (_, fs, _) = start(
        Bucket::new()
            .with("a.txt", b"hello")
            .with("dir/x", b"1")
            .with("dir/y/z", b"2")
            .with(".hid", b"h"),
    );
    let listing = fs.list(&RemotePath::root()).unwrap();
    assert_eq!(
        names(&*fs, "/"),
        [
            ("dir".into(), EntryKind::Dir),
            (".hid".into(), EntryKind::File),
            ("a.txt".into(), EntryKind::File)
        ]
    );
    let file = listing
        .entries
        .iter()
        .find(|e| listing.name(e) == "a.txt")
        .unwrap();
    assert!(file.size == Some(5) && file.modified.is_some());
    assert_eq!(
        names(&*fs, "/dir"),
        [("y".into(), EntryKind::Dir), ("x".into(), EntryKind::File)]
    );
}

#[test]
fn listings_follow_every_page() {
    let mut bucket = five_under_d();
    bucket.page_cap = 2;
    let (stub, fs, _) = start(bucket);
    assert_eq!(names(&*fs, "/d").len(), 5);
    let pages: Vec<_> = stub
        .requests()
        .into_iter()
        .filter(|r| r.has_param("continuation-token"))
        .collect();
    assert_eq!(pages.len(), 2);
}

#[test]
fn empty_folders_are_not_found_but_an_empty_root_lists_empty() {
    let (_, fs, _) = start(Bucket::new());
    assert!(fs.list(&RemotePath::root()).unwrap().is_empty());
    assert!(matches!(fs.list(&path("/nothing")), Err(FsError::NotFound)));
}

#[test]
fn a_folder_marker_makes_an_empty_folder_exist() {
    let (_, fs, _) = start(Bucket::new().with("empty/", b""));
    assert!(fs.list(&path("/empty")).unwrap().is_empty());
}

#[test]
fn the_starting_prefix_scopes_everything() {
    let (_, fs, bucket) =
        start_with_prefix(Bucket::new().with("p/a", b"1").with("other", b"2"), "/p/");
    assert_eq!(names(&*fs, "/"), [("a".into(), EntryKind::File)]);
    upload(&*fs, "/b", b"3").unwrap();
    assert!(bucket.get_object("p/b").is_some());
}

#[test]
fn stat_tells_files_folders_and_missing_paths_apart() {
    let (_, fs, _) = start(Bucket::new().with("f", b"abc").with("d/x", b"1"));
    let file = fs.stat(&path("/f")).unwrap();
    assert_eq!((file.kind, file.size), (EntryKind::File, Some(3)));
    assert!(file.modified.is_some());
    assert_eq!(fs.stat(&path("/d")).unwrap().kind, EntryKind::Dir);
    assert_eq!(fs.stat(&RemotePath::root()).unwrap().kind, EntryKind::Dir);
    assert!(matches!(fs.stat(&path("/missing")), Err(FsError::NotFound)));
}

#[test]
fn reads_whole_objects_and_ranges() {
    let (_, fs, _) = start(Bucket::new().with("f", b"0123456789"));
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
                start: 3,
                len: Some(0)
            }
        ),
        b""
    );
}

#[test]
fn a_server_that_ignores_the_range_is_an_error_not_wrong_data() {
    let mut bucket = Bucket::new().with("f", b"0123456789");
    bucket.ignore_range = true;
    let (_, fs, _) = start(bucket);
    let error = fs
        .open_read(
            &path("/f"),
            ByteRange {
                start: 2,
                len: Some(3),
            },
        )
        .err()
        .unwrap();
    assert!(
        matches!(&error, FsError::Protocol(text) if text.contains("ignored")),
        "{error:?}"
    );
}

#[test]
fn reading_a_missing_object_fails_with_not_found() {
    let (_, fs, _) = start(Bucket::new());
    assert!(matches!(
        fs.open_read(&path("/nope"), ByteRange::FULL),
        Err(FsError::NotFound)
    ));
}

#[test]
fn a_committed_upload_is_conditional_and_complete() {
    let (stub, fs, bucket) = start(Bucket::new());
    let big = vec![7u8; 600_000];
    upload(&*fs, "/new/big.bin", &big).unwrap();
    assert_eq!(bucket.get_object("new/big.bin").unwrap(), big);
    let put = stub
        .requests()
        .into_iter()
        .find(|r| r.method == "PUT")
        .unwrap();
    assert_eq!(put.header("if-none-match"), Some("*"));
    upload(&*fs, "/empty", b"").unwrap();
    assert_eq!(bucket.get_object("empty").unwrap(), b"");
}

#[test]
fn a_dropped_writer_uploads_nothing() {
    let (stub, fs, _) = start(Bucket::new());
    let mut writer = fs.create_new(&path("/x"), Some(7)).unwrap();
    writer.write_all(b"partial").unwrap();
    drop(writer);
    assert_eq!(stub.count("PUT"), 0);
}

#[test]
fn existing_objects_are_never_replaced() {
    let (stub, fs, bucket) = start(Bucket::new().with("f", b"old"));
    assert!(matches!(
        fs.create_new(&path("/f"), None),
        Err(FsError::AlreadyExists)
    ));
    assert_eq!(stub.count("PUT"), 0);
    let mut writer = fs.create_new(&path("/race"), None).unwrap();
    writer.write_all(b"mine").unwrap();
    bucket
        .objects
        .lock()
        .unwrap()
        .insert("race".to_owned(), b"theirs".to_vec());
    assert!(matches!(writer.commit(), Err(FsError::AlreadyExists)));
    assert_eq!(bucket.get_object("race").unwrap(), b"theirs");
}

#[test]
fn objects_over_five_gib_are_refused_up_front() {
    let (_, fs, _) = start(Bucket::new());
    let error = fs
        .create_new(&path("/huge"), Some(6 * 1024 * 1024 * 1024))
        .err()
        .unwrap();
    assert!(
        matches!(&error, FsError::Protocol(text) if text.contains("5 GiB")),
        "{error:?}"
    );
}

#[test]
fn mkdir_writes_a_marker_and_refuses_existing_folders() {
    let (_, fs, bucket) = start(Bucket::new().with("there/x", b"1"));
    fs.mkdir(&path("/made")).unwrap();
    assert_eq!(bucket.get_object("made/").unwrap(), b"");
    assert!(matches!(
        fs.mkdir(&path("/made")),
        Err(FsError::AlreadyExists)
    ));
    assert!(matches!(
        fs.mkdir(&path("/there")),
        Err(FsError::AlreadyExists)
    ));
    assert!(matches!(
        fs.mkdir(&RemotePath::root()),
        Err(FsError::AlreadyExists)
    ));
}

#[test]
fn removing_a_tree_deletes_page_by_page_in_batches() {
    let mut bucket = five_under_d().with("keep", b"k");
    bucket.page_cap = 2;
    let (stub, fs, bucket) = start(bucket);
    fs.remove(&path("/d"), RemoveMode::Tree).unwrap();
    assert_eq!(bucket.keys(), ["keep"]);
    assert_eq!(stub.count("POST"), 3);
}

#[test]
fn a_server_without_batch_delete_is_asked_once() {
    let mut bucket = five_under_d().with("e/1", b"1").with("e/2", b"2");
    bucket.batch_delete = false;
    let (stub, fs, bucket) = start(bucket);
    fs.remove(&path("/d"), RemoveMode::Tree).unwrap();
    fs.remove(&path("/e"), RemoveMode::Tree).unwrap();
    assert!(bucket.keys().is_empty());
    assert_eq!(stub.count("POST"), 1);
    assert_eq!(stub.count("DELETE"), 7);
}

#[test]
fn removing_nothing_is_not_found() {
    let (_, fs, _) = start(Bucket::new());
    assert!(matches!(
        fs.remove(&path("/d"), RemoveMode::Tree),
        Err(FsError::NotFound)
    ));
    assert!(matches!(
        fs.remove(&path("/f"), RemoveMode::File),
        Err(FsError::NotFound)
    ));
    assert!(matches!(
        fs.remove(&path("/d"), RemoveMode::EmptyDir),
        Err(FsError::NotFound)
    ));
    assert!(matches!(
        fs.remove(&RemotePath::root(), RemoveMode::Tree),
        Err(FsError::Unsupported)
    ));
}

#[test]
fn empty_dir_removal_only_takes_empty_folders() {
    let (_, fs, bucket) = start(
        Bucket::new()
            .with("full/", b"")
            .with("full/x", b"1")
            .with("empty/", b""),
    );
    assert!(
        matches!(fs.remove(&path("/full"), RemoveMode::EmptyDir), Err(FsError::Io(e)) if e.kind() == std::io::ErrorKind::DirectoryNotEmpty)
    );
    fs.remove(&path("/empty"), RemoveMode::EmptyDir).unwrap();
    assert_eq!(bucket.keys(), ["full/", "full/x"]);
    fs.remove(&path("/full/x"), RemoveMode::File).unwrap();
}

#[test]
fn moving_an_object_copies_then_deletes_and_never_overwrites() {
    let (stub, fs, bucket) = start(Bucket::new().with("a b", b"A").with("taken", b"T"));
    fs.rename(&path("/a b"), &path("/c d")).unwrap();
    assert_eq!(bucket.keys(), ["c d", "taken"]);
    assert!(matches!(
        fs.server_move(&path("/c d"), &path("/taken")),
        Err(FsError::AlreadyExists)
    ));
    assert!(matches!(
        fs.rename(&path("/nothing"), &path("/x")),
        Err(FsError::NotFound)
    ));
    let copy = stub
        .requests()
        .into_iter()
        .find(|r| r.header("x-amz-copy-source").is_some())
        .unwrap();
    assert_eq!(copy.header("x-amz-copy-source"), Some("/bkt/a%20b"));
}

#[test]
fn server_copy_keeps_the_source_and_copies_whole_folders() {
    let (_, fs, bucket) = start(Bucket::new().with("d/a", b"1").with("d/s/b", b"2"));
    fs.server_copy(&path("/d"), &path("/e")).unwrap();
    assert_eq!(bucket.keys(), ["d/a", "d/s/b", "e/a", "e/s/b"]);
    let error = fs.server_copy(&path("/d"), &path("/d/inner")).unwrap_err();
    assert!(
        matches!(&error, FsError::Protocol(text) if text.contains("into itself")),
        "{error:?}"
    );
}

#[test]
fn a_folder_move_that_fails_midway_keeps_every_source() {
    let mut bucket = Bucket::new()
        .with("d/a", b"1")
        .with("d/b", b"2")
        .with("d/c", b"3");
    bucket.fail_copy_to = Some("e/b".to_owned());
    let (_, fs, bucket) = start(bucket);
    let error = fs.rename(&path("/d"), &path("/e")).unwrap_err();
    assert!(
        matches!(&error, FsError::Protocol(text) if text.contains("only 1 objects were copied")),
        "{error:?}"
    );
    assert!(
        ["d/a", "d/b", "d/c"]
            .iter()
            .all(|key| bucket.get_object(key).is_some())
    );
}

#[test]
fn an_object_and_a_folder_of_one_name_get_a_display_alias() {
    let (_, fs, _) = start(Bucket::new().with("photo", b"obj").with("photo/x", b"1"));
    assert_eq!(
        names(&*fs, "/"),
        [
            ("photo".into(), EntryKind::Dir),
            ("photo (object)".into(), EntryKind::File)
        ]
    );
    assert_eq!(read_all(&*fs, "/photo (object)", ByteRange::FULL), b"obj");
    assert_eq!(fs.stat(&path("/photo (object)")).unwrap().size, Some(3));
}

#[test]
fn an_object_literally_named_like_an_alias_is_left_alone() {
    let (_, fs, _) = start(Bucket::new().with("a (object)", b"lit"));
    assert_eq!(read_all(&*fs, "/a (object)", ByteRange::FULL), b"lit");
}

#[test]
fn error_documents_decide_the_connection_error() {
    let connect_with = |status: u16, code: &'static str| {
        let stub = Stub::start(move |_| error(status, code));
        connect(&profile(&stub, ""), &secrets()).err().unwrap()
    };
    assert!(matches!(
        connect_with(403, "SignatureDoesNotMatch"),
        FsError::Auth(_)
    ));
    assert!(matches!(
        connect_with(403, "AccessDenied"),
        FsError::PermissionDenied
    ));
    assert!(
        matches!(connect_with(404, "NoSuchBucket"), FsError::Protocol(t) if t.contains("bucket"))
    );
}

#[test]
fn redirects_are_refused_with_advice() {
    let stub = Stub::start(|_| Response::new(301).header("Location", "https://elsewhere.example/"));
    let error = connect(&profile(&stub, ""), &secrets()).err().unwrap();
    assert!(
        matches!(&error, FsError::Protocol(text) if text.contains("redirect")),
        "{error:?}"
    );
    assert_eq!(stub.requests().len(), 1);
}

#[test]
fn signed_urls_never_appear_in_transport_errors() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let stub = Stub::start(|_| Response::new(200));
    let mut dead = profile(&stub, "");
    let ServerConfig::S3 { endpoint, .. } = &mut dead.config else {
        unreachable!()
    };
    *endpoint = format!("http://127.0.0.1:{}", closed.local_addr().unwrap().port());
    drop(closed);
    let error = connect(&dead, &secrets()).err().unwrap();
    assert!(error.is_connection_lost());
    assert!(!error.to_string().contains("Signature"), "{error}");
}

#[test]
fn the_capabilities_advertise_server_side_operations() {
    let (_, fs, _) = start(Bucket::new());
    let caps = fs.caps();
    assert!(
        caps.writable && caps.rename && caps.server_copy && caps.server_move && caps.ranged_read
    );
    assert_eq!(caps.max_streams, None);
}

const TOO_BIG: u64 = 6 * 1024 * 1024 * 1024;

/// A bucket that answers requests matching `deny` with its own response.
fn start_denying(
    bucket: Bucket,
    deny: impl Fn(&Request) -> Option<Response> + Send + Sync + 'static,
) -> (Arc<dyn FileSystem>, Arc<Bucket>) {
    let bucket = Arc::new(bucket);
    let shared = Arc::clone(&bucket);
    let stub = Stub::start(move |request| deny(request).unwrap_or_else(|| shared.handle(request)));
    let fs = connect(&profile(&stub, ""), &secrets()).expect("connects");
    (fs, bucket)
}

fn deny_deletes(request: &Request) -> Option<Response> {
    let deletes = request.method == "DELETE" || request.has_param("delete");
    deletes.then(|| error(403, "AccessDenied"))
}

fn protocol_text(result: Result<(), FsError>) -> String {
    match result {
        Err(FsError::Protocol(text)) => text,
        other => panic!("expected a protocol error, got {other:?}"),
    }
}

#[test]
fn the_bucket_root_is_neither_source_nor_target() {
    let (_, fs, _) = start(Bucket::new().with("a", b"1"));
    for (from, to) in [("/", "/x"), ("/a", "/")] {
        let refused = fs.rename(&path(from), &path(to));
        assert!(matches!(refused, Err(FsError::Unsupported)), "{from} {to}");
    }
}

#[test]
fn a_move_that_cannot_delete_says_the_copy_was_made() {
    let (fs, bucket) = start_denying(
        Bucket::new().with("a", b"1").with("d/x", b"2"),
        deny_deletes,
    );
    let object = protocol_text(fs.rename(&path("/a"), &path("/b")));
    assert!(object.contains("original could not be removed"), "{object}");
    let folder = protocol_text(fs.rename(&path("/d"), &path("/e")));
    assert!(
        folder.contains("originals could not be removed"),
        "{folder}"
    );
    assert_eq!(bucket.keys(), ["a", "b", "d/x", "e/x"]);
}

#[test]
fn a_folder_copy_that_fails_on_its_first_object_reports_the_cause() {
    let mut bucket = five_under_d();
    bucket.fail_copy_to = Some("e/a".to_owned());
    let (_, fs, bucket) = start(bucket);
    let failed = protocol_text(fs.rename(&path("/d"), &path("/e")));
    assert!(!failed.contains("objects were copied"), "{failed}");
    assert_eq!(bucket.keys().len(), 5);
}

#[test]
fn a_success_status_with_an_error_document_is_a_failed_copy() {
    let (fs, bucket) = start_denying(Bucket::new().with("a", b"1"), |request| {
        request
            .header("x-amz-copy-source")
            .map(|_| error(200, "AccessDenied"))
    });
    assert!(matches!(
        fs.rename(&path("/a"), &path("/b")),
        Err(FsError::PermissionDenied)
    ));
    assert_eq!(bucket.keys(), ["a"]);
}

#[test]
fn an_object_too_big_for_one_copy_request_stays_where_it_is() {
    let (fs, bucket) = start_denying(Bucket::new().with("big", b"1"), |request| {
        let asks_size = request.method == "HEAD" && request.path().ends_with("/big");
        asks_size.then(|| Response::new(200).header("Content-Length", &TOO_BIG.to_string()))
    });
    let refused = protocol_text(fs.rename(&path("/big"), &path("/other")));
    assert!(refused.contains("5 GiB"), "{refused}");
    assert_eq!(bucket.keys(), ["big"]);
}

/// A listing answer holding `d/a` and an object too big to copy.
fn listing_with_a_huge_object() -> String {
    let object = |key: &str, size: u64| {
        format!(
            "<Contents><Key>{key}</Key><LastModified>2009-10-12T17:50:30.000Z</LastModified><Size>{size}</Size></Contents>"
        )
    };
    format!(
        "<ListBucketResult xmlns=\"{NS}\"><Name>{NAME}</Name><IsTruncated>false</IsTruncated>{}{}</ListBucketResult>",
        object("d/a", 1),
        object("d/big", TOO_BIG)
    )
}

#[test]
fn a_folder_copy_stops_at_an_object_too_big_and_says_how_far_it_got() {
    let (fs, bucket) = start_denying(Bucket::new().with("d/a", b"1"), |request| {
        let whole_folder = request.param("prefix").as_deref() == Some("d/")
            && !request.has_param("delimiter")
            && request.param("max-keys").as_deref() != Some("1");
        whole_folder.then(|| Response::new(200).body(listing_with_a_huge_object()))
    });
    let refused = protocol_text(fs.rename(&path("/d"), &path("/e")));
    assert!(refused.contains("only 1 objects were copied"), "{refused}");
    assert_eq!(bucket.keys(), ["d/a", "e/a"]);
}
