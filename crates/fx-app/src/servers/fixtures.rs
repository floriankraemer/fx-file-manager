//! Shared builders and fakes for the tests of the servers module and the explorer.

use super::Dialer;
use fx_core::{
    ByteRange, Caps, FileSystem, FsError, FsResult, FsWriter, Listing, LocalFs, RemoteLocation,
    RemotePath, RemoveMode, ServerId, Stat,
};
use fx_remote::{Secrets, ServerConfig, ServerProfile};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(crate) fn sid(id: &str) -> ServerId {
    ServerId::new(id).unwrap()
}

pub(crate) fn profile(id: &str, config: ServerConfig) -> ServerProfile {
    ServerProfile {
        id: sid(id),
        name: id.to_owned(),
        color: None,
        icon: None,
        starting_folder: RemotePath::root(),
        config,
    }
}

pub(crate) fn ssh_config(host: &str) -> ServerConfig {
    ServerConfig::Ssh {
        host_or_alias: host.to_owned(),
        port: None,
    }
}

pub(crate) fn ssh(id: &str) -> ServerProfile {
    profile(id, ssh_config(&format!("{id}.example")))
}

pub(crate) fn remote_at(id: &str, path: &str) -> RemoteLocation {
    RemoteLocation {
        kind: fx_core::ProviderKind::Sftp,
        server: sid(id),
        path: RemotePath::new(path).unwrap(),
    }
}

/// A file system that serves this machine's folders under their own slash paths, with switchable capabilities and failures.
pub(crate) struct FakeFs {
    caps: Caps,
    pub(crate) alive: AtomicBool,
    pub(crate) keep_alives: AtomicUsize,
    pub(crate) list_error: Mutex<Option<FsError>>,
}

impl FakeFs {
    pub(crate) fn new(caps: Caps) -> Arc<Self> {
        Arc::new(Self {
            caps,
            alive: AtomicBool::new(true),
            keep_alives: AtomicUsize::new(0),
            list_error: Mutex::new(None),
        })
    }

    pub(crate) fn fail_listing(&self, error: FsError) {
        *self.list_error.lock().unwrap() = Some(error);
    }

    pub(crate) fn heal(&self) {
        *self.list_error.lock().unwrap() = None;
    }
}

impl FileSystem for FakeFs {
    fn caps(&self) -> Caps {
        self.caps
    }

    fn list(&self, path: &RemotePath) -> FsResult<Listing> {
        let error = self.list_error.lock().unwrap().as_ref().map(clone_error);
        if let Some(error) = error {
            return Err(error);
        }
        LocalFs.list(path)
    }

    fn stat(&self, path: &RemotePath) -> FsResult<Stat> {
        LocalFs.stat(path)
    }

    fn open_read(&self, path: &RemotePath, range: ByteRange) -> FsResult<Box<dyn Read + Send>> {
        LocalFs.open_read(path, range)
    }

    fn create_new(&self, path: &RemotePath, len_hint: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
        LocalFs.create_new(path, len_hint)
    }

    fn mkdir(&self, path: &RemotePath) -> FsResult<()> {
        LocalFs.mkdir(path)
    }

    fn rename(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        LocalFs.rename(from, to)
    }

    fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
        LocalFs.remove(path, mode)
    }

    fn keep_alive(&self) -> FsResult<()> {
        self.keep_alives.fetch_add(1, Ordering::SeqCst);
        if self.alive.load(Ordering::SeqCst) {
            return Ok(());
        }
        Err(FsError::Connection("gone".to_owned()))
    }
}

fn clone_error(error: &FsError) -> FsError {
    match error {
        FsError::Connection(text) => FsError::Connection(text.clone()),
        FsError::Auth(text) => FsError::Auth(text.clone()),
        FsError::NotFound => FsError::NotFound,
        other => FsError::Protocol(other.to_string()),
    }
}

/// Answers every dial with the same file system, or with a failure, after an optional delay; records what it was given.
pub(crate) struct FakeDialer {
    pub(crate) fs: Arc<FakeFs>,
    pub(crate) delay: Duration,
    pub(crate) failure: Mutex<Option<String>>,
    pub(crate) dials: AtomicUsize,
    pub(crate) entered: Mutex<Vec<Secrets>>,
}

impl FakeDialer {
    pub(crate) fn new(fs: Arc<FakeFs>) -> Arc<Self> {
        Arc::new(Self {
            fs,
            delay: Duration::ZERO,
            failure: Mutex::new(None),
            dials: AtomicUsize::new(0),
            entered: Mutex::new(Vec::new()),
        })
    }

    pub(crate) fn slow(fs: Arc<FakeFs>, delay: Duration) -> Arc<Self> {
        Arc::new(Self {
            delay,
            ..Arc::into_inner(Self::new(fs)).unwrap()
        })
    }

    pub(crate) fn dial_count(&self) -> usize {
        self.dials.load(Ordering::SeqCst)
    }
}

impl Dialer for FakeDialer {
    fn dial(&self, _profile: &ServerProfile, entered: &Secrets) -> FsResult<Arc<dyn FileSystem>> {
        self.dials.fetch_add(1, Ordering::SeqCst);
        self.entered.lock().unwrap().push(entered.clone());
        std::thread::sleep(self.delay);
        if let Some(reason) = self.failure.lock().unwrap().clone() {
            return Err(FsError::Auth(reason));
        }
        Ok(Arc::clone(&self.fs) as Arc<dyn FileSystem>)
    }
}
