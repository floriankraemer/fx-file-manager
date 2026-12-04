//! S3 and S3-compatible object stores (AWS, R2, B2, MinIO) as a folder tree.
//!
//! Folders are key prefixes; the connection is stateless HTTP, so there is nothing to keep alive.

mod connect;
mod copy;
mod errors;
mod keys;
mod listing;
mod ops;
mod read;
mod session;
mod time;
mod write;

use crate::profile::ServerProfile;
use crate::runtime::RemoteRuntime;
use crate::secrets::Secrets;
use fx_core::{
    ByteRange, Caps, FileSystem, FsResult, FsWriter, Listing, RemotePath, RemoveMode, Stat,
};
use session::Session;
use std::io::Read;
use std::sync::Arc;

const CAPS: Caps = Caps {
    writable: true,
    rename: true,
    set_permissions: false,
    server_copy: true,
    server_move: true,
    ranged_read: true,
    trash: false,
    open_with: false,
    max_streams: None,
};

struct S3Fs {
    session: Arc<Session>,
}

pub(crate) fn connect(
    profile: &ServerProfile,
    secrets: &Secrets,
    runtime: &'static RemoteRuntime,
) -> FsResult<Arc<dyn FileSystem>> {
    let session = Arc::new(connect::open(profile, secrets, runtime)?);
    Ok(Arc::new(S3Fs { session }))
}

impl FileSystem for S3Fs {
    fn caps(&self) -> Caps {
        CAPS
    }

    fn list(&self, path: &RemotePath) -> FsResult<Listing> {
        self.session.list_dir(path)
    }

    fn stat(&self, path: &RemotePath) -> FsResult<Stat> {
        self.session.stat_path(path)
    }

    fn open_read(&self, path: &RemotePath, range: ByteRange) -> FsResult<Box<dyn Read + Send>> {
        read::open_read(&self.session, path, range)
    }

    fn create_new(&self, path: &RemotePath, len_hint: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
        write::create_new(&self.session, path, len_hint)
    }

    fn mkdir(&self, path: &RemotePath) -> FsResult<()> {
        self.session.mkdir(path)
    }

    fn rename(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        self.session.transfer(from, to, true)
    }

    fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
        self.session.remove(path, mode)
    }

    fn server_copy(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        self.session.transfer(from, to, false)
    }

    fn server_move(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        self.session.transfer(from, to, true)
    }
}
