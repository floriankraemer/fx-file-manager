//! The remote copy engine against an in-memory `FileSystem` with failure injection.

use fx_core::{
    ByteRange, Caps, ConflictPolicy, Endpoint, EntryKind, FileSystem, FsError, FsResult, FsWriter,
    Listing, Op, RemoteItem, RemotePath, RemoteRequest, RemoveMode, Resolution, Stat, Summary,
    Transfer,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, Cursor, Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone)]
enum Node {
    Dir,
    File(Vec<u8>, SystemTime),
}

#[derive(Default)]
struct Faults {
    unreadable: HashSet<String>,
    /// Destination path to the number of renames onto it that still fail.
    rename_fails: HashMap<String, usize>,
    server_copy_unsupported: bool,
}

struct Inner {
    nodes: Mutex<BTreeMap<String, Node>>,
    caps: Caps,
    faults: Mutex<Faults>,
    streams: AtomicUsize,
    peak: AtomicUsize,
    server_copies: AtomicUsize,
    write_delay: Duration,
}

#[derive(Clone)]
struct Mem(Arc<Inner>);

struct Slot(Arc<Inner>);

impl Slot {
    fn take(inner: &Arc<Inner>) -> Self {
        let now = inner.streams.fetch_add(1, Ordering::SeqCst) + 1;
        inner.peak.fetch_max(now, Ordering::SeqCst);
        Self(inner.clone())
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.streams.fetch_sub(1, Ordering::SeqCst);
    }
}

struct Reader {
    data: Cursor<Vec<u8>>,
    _slot: Slot,
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.data.read(buf)
    }
}

struct Writer {
    mem: Mem,
    path: String,
    buf: Vec<u8>,
    committed: bool,
    _slot: Slot,
}

impl Write for Writer {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        sleep(self.mem.0.write_delay);
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl FsWriter for Writer {
    fn commit(mut self: Box<Self>) -> FsResult<()> {
        let data = std::mem::take(&mut self.buf);
        self.mem.put(&self.path, &data);
        self.committed = true;
        Ok(())
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        if !self.committed {
            self.mem.nodes().remove(&self.path);
        }
    }
}

fn writable() -> Caps {
    Caps {
        writable: true,
        rename: true,
        ..Caps::NONE
    }
}

impl Mem {
    fn new(caps: Caps) -> Self {
        Self::slow(caps, Duration::ZERO)
    }

    fn slow(caps: Caps, write_delay: Duration) -> Self {
        let nodes = BTreeMap::from([("/".to_owned(), Node::Dir)]);
        Self(Arc::new(Inner {
            nodes: Mutex::new(nodes),
            caps,
            faults: Mutex::default(),
            streams: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
            server_copies: AtomicUsize::new(0),
            write_delay,
        }))
    }

    fn nodes(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Node>> {
        self.0.nodes.lock().unwrap()
    }

    fn faults(&self) -> std::sync::MutexGuard<'_, Faults> {
        self.0.faults.lock().unwrap()
    }

    fn put(&self, path: &str, data: &[u8]) {
        self.nodes().insert(
            path.to_owned(),
            Node::File(data.to_vec(), SystemTime::now()),
        );
    }

    fn dir(&self, path: &str) {
        self.nodes().insert(path.to_owned(), Node::Dir);
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        match self.nodes().get(path)? {
            Node::File(data, _) => Some(data.clone()),
            Node::Dir => None,
        }
    }

    fn names(&self) -> Vec<String> {
        self.nodes().keys().filter(|k| *k != "/").cloned().collect()
    }

    fn peak(&self) -> usize {
        self.0.peak.load(Ordering::SeqCst)
    }

    fn has_parent_dir(nodes: &BTreeMap<String, Node>, path: &str) -> bool {
        let parent = path
            .rsplit_once('/')
            .map_or("/", |(p, _)| if p.is_empty() { "/" } else { p });
        matches!(nodes.get(parent), Some(Node::Dir))
    }
}

fn children(nodes: &BTreeMap<String, Node>, dir: &str) -> Vec<(String, Node)> {
    let prefix = if dir == "/" {
        "/".to_owned()
    } else {
        format!("{dir}/")
    };
    nodes
        .iter()
        .filter_map(|(key, node)| {
            let rest = key.strip_prefix(&prefix)?;
            (!rest.is_empty() && !rest.contains('/')).then(|| (rest.to_owned(), node.clone()))
        })
        .collect()
}

impl FileSystem for Mem {
    fn caps(&self) -> Caps {
        self.0.caps
    }

    fn list(&self, path: &RemotePath) -> FsResult<Listing> {
        let nodes = self.nodes();
        if !matches!(nodes.get(path.as_str()), Some(Node::Dir)) {
            return Err(FsError::NotFound);
        }
        let mut listing = Listing::default();
        for (name, node) in children(&nodes, path.as_str()) {
            let (kind, size) = match node {
                Node::Dir => (EntryKind::Dir, None),
                Node::File(data, _) => (EntryKind::File, Some(data.len() as u64)),
            };
            listing.push(name.as_ref(), kind, false, 0)?;
            listing.entries.last_mut().unwrap().size = size;
        }
        Ok(listing)
    }

    fn stat(&self, path: &RemotePath) -> FsResult<Stat> {
        let node = self.nodes().get(path.as_str()).cloned();
        let (kind, size, modified) = match node.ok_or(FsError::NotFound)? {
            Node::Dir => (EntryKind::Dir, None, None),
            Node::File(data, at) => (EntryKind::File, Some(data.len() as u64), Some(at)),
        };
        Ok(Stat {
            kind,
            size,
            modified,
            created: None,
            mode: None,
        })
    }

    fn open_read(&self, path: &RemotePath, range: ByteRange) -> FsResult<Box<dyn Read + Send>> {
        if self.faults().unreadable.contains(path.as_str()) {
            return Err(FsError::Connection("injected read failure".into()));
        }
        let data = self.read(path.as_str()).ok_or(FsError::NotFound)?;
        let mut cursor = Cursor::new(data);
        cursor.set_position(range.start);
        Ok(Box::new(Reader {
            data: cursor,
            _slot: Slot::take(&self.0),
        }))
    }

    fn create_new(&self, path: &RemotePath, _hint: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
        let mut nodes = self.nodes();
        if nodes.contains_key(path.as_str()) {
            return Err(FsError::AlreadyExists);
        }
        if !Self::has_parent_dir(&nodes, path.as_str()) {
            return Err(FsError::NotFound);
        }
        nodes.insert(
            path.as_str().to_owned(),
            Node::File(Vec::new(), SystemTime::now()),
        );
        Ok(Box::new(Writer {
            mem: self.clone(),
            path: path.as_str().to_owned(),
            buf: Vec::new(),
            committed: false,
            _slot: Slot::take(&self.0),
        }))
    }

    fn mkdir(&self, path: &RemotePath) -> FsResult<()> {
        let mut nodes = self.nodes();
        if nodes.contains_key(path.as_str()) {
            return Err(FsError::AlreadyExists);
        }
        if !Self::has_parent_dir(&nodes, path.as_str()) {
            return Err(FsError::NotFound);
        }
        nodes.insert(path.as_str().to_owned(), Node::Dir);
        Ok(())
    }

    fn rename(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        let mut faults = self.faults();
        if let Some(left) = faults.rename_fails.get_mut(to.as_str()).filter(|n| **n > 0) {
            *left -= 1;
            return Err(FsError::Protocol("injected rename failure".into()));
        }
        drop(faults);
        let mut nodes = self.nodes();
        if nodes.contains_key(to.as_str()) {
            return Err(FsError::AlreadyExists);
        }
        let below = format!("{}/", from.as_str());
        let moved: Vec<String> = nodes
            .keys()
            .filter(|k| *k == from.as_str() || k.starts_with(&below))
            .cloned()
            .collect();
        if moved.is_empty() {
            return Err(FsError::NotFound);
        }
        for key in moved {
            let node = nodes.remove(&key).unwrap();
            nodes.insert(
                format!("{}{}", to.as_str(), &key[from.as_str().len()..]),
                node,
            );
        }
        Ok(())
    }

    fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
        let mut nodes = self.nodes();
        let below = format!("{}/", path.as_str());
        if !nodes.contains_key(path.as_str()) {
            return Err(FsError::NotFound);
        }
        if mode == RemoveMode::EmptyDir && nodes.keys().any(|k| k.starts_with(&below)) {
            return Err(FsError::Protocol("not empty".into()));
        }
        nodes.retain(|k, _| k != path.as_str() && !k.starts_with(&below));
        Ok(())
    }

    fn server_copy(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        self.0.server_copies.fetch_add(1, Ordering::SeqCst);
        if self.faults().server_copy_unsupported {
            return Err(FsError::Unsupported);
        }
        let data = self.read(from.as_str()).ok_or(FsError::NotFound)?;
        self.put(to.as_str(), &data);
        Ok(())
    }
}

fn at(mem: &Mem, server: &str, path: &str) -> Endpoint {
    Endpoint::remote(
        format!("sftp://{server}{path}").parse().unwrap(),
        Arc::new(mem.clone()),
    )
}

fn request(
    pairs: Vec<(Endpoint, Endpoint)>,
    op: Op,
    policy: ConflictPolicy,
    workers: usize,
) -> RemoteRequest {
    let items = pairs
        .into_iter()
        .map(|(src, dst)| RemoteItem { src, dst })
        .collect();
    RemoteRequest {
        items,
        op,
        policy,
        workers,
    }
}

fn run(pairs: Vec<(Endpoint, Endpoint)>, op: Op, policy: ConflictPolicy) -> Summary {
    Transfer::start_remote(request(pairs, op, policy, 4), || {}).join()
}

fn tree(mem: &Mem) {
    mem.dir("/src");
    mem.dir("/src/sub");
    mem.put("/src/a", b"alpha");
    mem.put("/src/sub/b", b"bravo");
}

#[test]
fn a_tree_is_copied_between_two_servers() {
    let (a, b) = (Mem::new(writable()), Mem::new(writable()));
    tree(&a);
    let s = run(
        vec![(at(&a, "a", "/src"), at(&b, "b", "/dst"))],
        Op::Copy,
        ConflictPolicy::Skip,
    );
    assert_eq!(
        (s.files, s.bytes, s.items_done, s.error_count()),
        (2, 10, 1, 0)
    );
    assert_eq!(b.read("/dst/a").unwrap(), b"alpha");
    assert_eq!(b.read("/dst/sub/b").unwrap(), b"bravo");
    assert!(a.read("/src/a").is_some());
}

#[test]
fn upload_and_download_go_through_the_local_disk() {
    let t = tempfile::tempdir().unwrap();
    let remote = Mem::new(writable());
    std::fs::create_dir_all(t.path().join("up/inner")).unwrap();
    std::fs::write(t.path().join("up/inner/f"), b"local").unwrap();
    let up = (
        Endpoint::local(&t.path().join("up")).unwrap(),
        at(&remote, "r", "/up"),
    );
    assert_eq!(
        run(vec![up], Op::Copy, ConflictPolicy::Skip).error_count(),
        0
    );
    assert_eq!(remote.read("/up/inner/f").unwrap(), b"local");

    let down = (
        at(&remote, "r", "/up"),
        Endpoint::local(&t.path().join("down")).unwrap(),
    );
    assert_eq!(
        run(vec![down], Op::Copy, ConflictPolicy::Skip).error_count(),
        0
    );
    assert_eq!(
        std::fs::read(t.path().join("down/inner/f")).unwrap(),
        b"local"
    );
}

#[test]
fn skip_leaves_an_existing_file_and_counts_it() {
    let (a, b) = (Mem::new(writable()), Mem::new(writable()));
    a.dir("/src");
    a.put("/src/f", b"new");
    b.dir("/dst");
    b.put("/dst/f", b"old");
    let s = run(
        vec![(at(&a, "a", "/src/f"), at(&b, "b", "/dst/f"))],
        Op::Copy,
        ConflictPolicy::Skip,
    );
    assert_eq!((s.skipped, s.items_done), (1, 0));
    assert_eq!(b.read("/dst/f").unwrap(), b"old");
}

#[test]
fn keep_both_writes_a_numbered_sibling() {
    let (a, b) = (Mem::new(writable()), Mem::new(writable()));
    a.put("/f", b"new");
    b.put("/f", b"old");
    let s = run(
        vec![(at(&a, "a", "/f"), at(&b, "b", "/f"))],
        Op::Copy,
        ConflictPolicy::KeepBoth,
    );
    assert_eq!(s.error_count(), 0);
    assert_eq!(b.read("/f").unwrap(), b"old");
    let other = b.names().into_iter().find(|n| n != "/f").unwrap();
    assert!(other.starts_with("/f "), "{other}");
    assert_eq!(b.read(&other).unwrap(), b"new");
}

#[test]
fn overwrite_swaps_the_staged_file_in_and_leaves_no_leftovers() {
    let (a, b) = (Mem::new(writable()), Mem::new(writable()));
    a.put("/f", b"new");
    b.put("/f", b"old");
    let s = run(
        vec![(at(&a, "a", "/f"), at(&b, "b", "/f"))],
        Op::Copy,
        ConflictPolicy::Overwrite,
    );
    assert_eq!(s.error_count(), 0);
    assert_eq!(b.names(), ["/f"]);
    assert_eq!(b.read("/f").unwrap(), b"new");
}

#[test]
fn overwrite_without_rename_support_fails_and_keeps_the_old_file() {
    let (a, b) = (
        Mem::new(writable()),
        Mem::new(Caps {
            rename: false,
            ..writable()
        }),
    );
    a.put("/f", b"new");
    b.put("/f", b"old");
    let s = run(
        vec![(at(&a, "a", "/f"), at(&b, "b", "/f"))],
        Op::Copy,
        ConflictPolicy::Overwrite,
    );
    assert_eq!(s.error_count(), 1);
    assert_eq!(b.names(), ["/f"]);
    assert_eq!(b.read("/f").unwrap(), b"old");
}

#[test]
fn a_failed_swap_restores_the_old_file_and_removes_the_staging_name() {
    let (a, b) = (Mem::new(writable()), Mem::new(writable()));
    a.put("/f", b"new");
    b.put("/f", b"old");
    b.faults().rename_fails.insert("/f".into(), 1);
    let s = run(
        vec![(at(&a, "a", "/f"), at(&b, "b", "/f"))],
        Op::Copy,
        ConflictPolicy::Overwrite,
    );
    assert_eq!(s.error_count(), 1);
    assert_eq!(b.names(), ["/f"]);
    assert_eq!(b.read("/f").unwrap(), b"old");
}

#[test]
fn a_swap_that_cannot_restore_names_the_kept_backup() {
    let (a, b) = (Mem::new(writable()), Mem::new(writable()));
    a.put("/f", b"new");
    b.put("/f", b"old");
    b.faults().rename_fails.insert("/f".into(), 2);
    let s = run(
        vec![(at(&a, "a", "/f"), at(&b, "b", "/f"))],
        Op::Copy,
        ConflictPolicy::Overwrite,
    );
    let message = &s.errors.iter().find(|e| !e.warning).unwrap().message;
    assert!(
        message.contains("the previous file was kept as"),
        "{message}"
    );
    let backup = b.names().into_iter().find(|n| n != "/f").unwrap();
    assert_eq!(b.read(&backup).unwrap(), b"old");
}

#[test]
fn a_clash_waits_for_the_user_and_obeys_the_answer() {
    let (a, b) = (Mem::new(writable()), Mem::new(writable()));
    a.put("/f", b"new");
    b.put("/f", b"old");
    let req = request(
        vec![(at(&a, "a", "/f"), at(&b, "b", "/f"))],
        Op::Copy,
        ConflictPolicy::Ask,
        1,
    );
    let transfer = Transfer::start_remote(req, || {});
    let deadline = Instant::now() + Duration::from_secs(10);
    let id = loop {
        if let Some(conflict) = transfer.handle().conflicts().first() {
            break conflict.id;
        }
        assert!(Instant::now() < deadline, "no conflict was raised");
        sleep(Duration::from_millis(5));
    };
    transfer
        .handle()
        .answer_conflict(id, Resolution::Skip, false);
    assert_eq!(transfer.join().skipped, 1);
    assert_eq!(b.read("/f").unwrap(), b"old");
}

#[test]
fn a_failed_read_leaves_no_partial_file_and_the_move_keeps_its_source() {
    let (a, b) = (Mem::new(writable()), Mem::new(writable()));
    tree(&a);
    a.faults().unreadable.insert("/src/sub/b".into());
    let s = run(
        vec![(at(&a, "a", "/src"), at(&b, "b", "/dst"))],
        Op::Move,
        ConflictPolicy::Skip,
    );
    assert_eq!(s.error_count(), 1);
    assert_eq!(s.kept_sources.len(), 1);
    assert!(b.read("/dst/sub/b").is_none());
    assert_eq!(b.read("/dst/a").unwrap(), b"alpha");
    assert_eq!(a.read("/src/sub/b").unwrap(), b"bravo");
}

#[test]
fn a_clean_move_between_servers_removes_the_source() {
    let (a, b) = (Mem::new(writable()), Mem::new(writable()));
    tree(&a);
    let s = run(
        vec![(at(&a, "a", "/src"), at(&b, "b", "/dst"))],
        Op::Move,
        ConflictPolicy::Skip,
    );
    assert_eq!((s.error_count(), s.kept_sources.len()), (0, 0));
    assert_eq!(a.names(), Vec::<String>::new());
    assert_eq!(b.read("/dst/sub/b").unwrap(), b"bravo");
}

#[test]
fn a_move_within_one_server_is_a_rename_and_streams_nothing() {
    let a = Mem::new(writable());
    tree(&a);
    let s = run(
        vec![(at(&a, "a", "/src"), at(&a, "a", "/moved"))],
        Op::Move,
        ConflictPolicy::Skip,
    );
    assert_eq!(s.error_count(), 0);
    assert_eq!(a.peak(), 0);
    assert_eq!(a.read("/moved/sub/b").unwrap(), b"bravo");
    assert!(a.read("/src/a").is_none());
}

#[test]
fn a_folder_cannot_be_copied_into_itself() {
    let a = Mem::new(writable());
    tree(&a);
    let s = run(
        vec![(at(&a, "a", "/src"), at(&a, "a", "/src/inside"))],
        Op::Copy,
        ConflictPolicy::Skip,
    );
    assert_eq!(s.error_count(), 1);
    assert!(a.read("/src/inside/a").is_none());
    assert!(!a.names().contains(&"/src/inside".to_owned()));
}

#[test]
fn hostile_listing_names_are_refused_and_nothing_escapes_the_destination() {
    let (a, b) = (Mem::new(writable()), Mem::new(writable()));
    a.dir("/src");
    a.put("/src/ok", b"fine");
    a.put("/src/..", b"escape");
    let s = run(
        vec![(at(&a, "a", "/src"), at(&b, "b", "/dst"))],
        Op::Copy,
        ConflictPolicy::Skip,
    );
    assert_eq!(s.error_count(), 1);
    assert_eq!(b.names(), ["/dst", "/dst/ok"]);
}

#[test]
fn same_server_copy_stays_on_the_server_when_it_can() {
    let a = Mem::new(Caps {
        server_copy: true,
        ..writable()
    });
    a.put("/f", b"data");
    let s = run(
        vec![(at(&a, "a", "/f"), at(&a, "a", "/g"))],
        Op::Copy,
        ConflictPolicy::Skip,
    );
    assert_eq!((s.error_count(), s.bytes), (0, 4));
    assert_eq!(a.0.server_copies.load(Ordering::SeqCst), 1);
    assert_eq!(a.peak(), 0);
    assert_eq!(a.read("/g").unwrap(), b"data");
}

#[test]
fn a_server_that_refuses_server_copy_gets_the_bytes_streamed() {
    let a = Mem::new(Caps {
        server_copy: true,
        ..writable()
    });
    a.faults().server_copy_unsupported = true;
    a.put("/f", b"data");
    let s = run(
        vec![(at(&a, "a", "/f"), at(&a, "a", "/g"))],
        Op::Copy,
        ConflictPolicy::Skip,
    );
    assert_eq!(s.error_count(), 0);
    assert!(a.peak() > 0);
    assert_eq!(a.read("/g").unwrap(), b"data");
}

fn many_files(mem: &Mem, count: usize) {
    mem.dir("/src");
    for n in 0..count {
        mem.put(&format!("/src/f{n}"), b"x");
    }
}

#[test]
fn workers_respect_the_stream_limit_of_the_destination() {
    let a = Mem::new(writable());
    let b = Mem::slow(
        Caps {
            max_streams: Some(3),
            ..writable()
        },
        Duration::from_millis(30),
    );
    many_files(&a, 9);
    let req = request(
        vec![(at(&a, "a", "/src"), at(&b, "b", "/dst"))],
        Op::Copy,
        ConflictPolicy::Skip,
        8,
    );
    assert_eq!(Transfer::start_remote(req, || {}).join().error_count(), 0);
    assert!(b.peak() <= 3, "peak {}", b.peak());
    assert!(b.peak() >= 2, "no concurrency, peak {}", b.peak());
}

#[test]
fn a_copy_within_one_server_counts_two_streams_per_worker() {
    let a = Mem::slow(
        Caps {
            max_streams: Some(4),
            ..writable()
        },
        Duration::from_millis(30),
    );
    many_files(&a, 8);
    let req = request(
        vec![(at(&a, "a", "/src"), at(&a, "a", "/dst"))],
        Op::Copy,
        ConflictPolicy::Skip,
        8,
    );
    assert_eq!(Transfer::start_remote(req, || {}).join().error_count(), 0);
    assert!(a.peak() <= 4, "peak {}", a.peak());
}

#[test]
fn cancel_stops_the_transfer_and_leaves_only_complete_files() {
    let a = Mem::new(writable());
    let b = Mem::slow(writable(), Duration::from_millis(20));
    many_files(&a, 40);
    let req = request(
        vec![(at(&a, "a", "/src"), at(&b, "b", "/dst"))],
        Op::Copy,
        ConflictPolicy::Skip,
        2,
    );
    let transfer = Transfer::start_remote(req, || {});
    sleep(Duration::from_millis(100));
    transfer.handle().cancel();
    let s = transfer.join();
    assert!(s.cancelled);
    assert_eq!(s.items_done, 0);
    let files = b
        .names()
        .into_iter()
        .filter(|n| n.starts_with("/dst/f"))
        .count();
    assert!(files < 40, "{files}");
    assert!(
        b.names()
            .iter()
            .filter(|n| n.starts_with("/dst/f"))
            .all(|n| b.read(n).unwrap() == b"x")
    );
}

#[test]
fn into_dir_keeps_each_source_name() {
    let (a, b) = (Mem::new(writable()), Mem::new(writable()));
    a.put("/one", b"1");
    a.put("/two", b"2");
    b.dir("/dest");
    let sources = vec![at(&a, "a", "/one"), at(&a, "a", "/two")];
    let req = RemoteRequest::into_dir(
        sources,
        &at(&b, "b", "/dest"),
        Op::Copy,
        ConflictPolicy::Skip,
        2,
    )
    .unwrap();
    assert_eq!(Transfer::start_remote(req, || {}).join().error_count(), 0);
    assert_eq!(b.names(), ["/dest", "/dest/one", "/dest/two"]);
}
