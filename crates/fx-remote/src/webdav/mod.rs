//! WebDAV provider: PROPFIND listings, streamed GET, spooled PUT, and MKCOL/MOVE/COPY/DELETE.
//!
//! Redirects are never followed (apart from the trailing-slash form of a collection): the user is told the final address.

mod connect;
mod endpoint;
mod http;
mod listing;
mod ops;
mod read;
mod write;
mod xml;

pub(crate) use connect::connect;

use fx_core::{
    ByteRange, Caps, FileSystem, FsResult, FsWriter, Listing, RemotePath, RemoveMode, Stat,
};
use http::Session;
use std::io::Read;
use std::sync::Arc;

struct WebDavFs {
    session: Arc<Session>,
}

impl WebDavFs {
    fn new(session: Arc<Session>) -> Self {
        Self { session }
    }
}

impl FileSystem for WebDavFs {
    fn caps(&self) -> Caps {
        Caps {
            writable: true,
            rename: true,
            set_permissions: false,
            server_copy: true,
            server_move: true,
            // Servers that ignore Range still work, by reading and dropping the leading bytes.
            ranged_read: true,
            trash: false,
            open_with: false,
            max_streams: None,
        }
    }

    fn list(&self, path: &RemotePath) -> FsResult<Listing> {
        listing::list(&self.session, path)
    }

    fn stat(&self, path: &RemotePath) -> FsResult<Stat> {
        listing::stat(&self.session, path)
    }

    fn open_read(&self, path: &RemotePath, range: ByteRange) -> FsResult<Box<dyn Read + Send>> {
        read::open_read(&self.session, path, range)
    }

    fn create_new(&self, path: &RemotePath, _len_hint: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
        write::create_new(&self.session, path)
    }

    fn mkdir(&self, path: &RemotePath) -> FsResult<()> {
        ops::mkdir(&self.session, path)
    }

    fn rename(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        ops::transfer(&self.session, "MOVE", from, to)
    }

    fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
        ops::remove(&self.session, path, mode)
    }

    fn keep_alive(&self) -> FsResult<()> {
        listing::keep_alive(&self.session)
    }

    fn server_copy(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        ops::transfer(&self.session, "COPY", from, to)
    }

    fn server_move(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        ops::transfer(&self.session, "MOVE", from, to)
    }
}
