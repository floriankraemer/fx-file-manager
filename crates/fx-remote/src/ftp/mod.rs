//! FTP and FTPS, with the blocking suppaftp client.
//!
//! Two control connections serve every call, one call each at a time (see [`gate`]).
//! A streaming reader or writer keeps its connection for the whole transfer, so a copy within one
//! server uses both. [`Caps::max_streams`] reports the pool size, so the transfer engine never runs more streams
//! than there are connections; a stream opened beyond that (a preview during a transfer) waits, and gives up
//! with an error after [`STREAM_WAIT`].
//! The client is blocking, so no call goes through the Tokio runtime and none can deadlock on it.

mod connect;
mod error;
mod gate;
mod listing;
mod ops;
mod paths;
mod read;
mod write;

#[cfg(test)]
mod stub_tests;

use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fx_core::{
    ByteRange, Caps, EntryKind, FileSystem, FsError, FsResult, FsWriter, Listing, RemotePath,
    RemoveMode, Stat,
};

use crate::profile::ServerProfile;
use crate::runtime::RemoteRuntime;
use crate::secrets::Secrets;
use std::time::Duration;

use connect::{Dialer, Session};
use gate::{Gate, Lease};
use listing::{Meta, to_listing};
use paths::server_path;

/// Longest an upload or download waits for a free connection. Streams that each hold one while
/// waiting for another (two copies within one server) would otherwise wait on each other forever,
/// so the wait must end; it is long because a holder may be a large transfer that is making progress.
const STREAM_WAIT: Duration = Duration::from_secs(10 * 60);

pub(crate) fn connect(
    profile: &ServerProfile,
    secrets: &Secrets,
    _runtime: &'static RemoteRuntime,
) -> FsResult<Arc<dyn FileSystem>> {
    let dialer = Dialer::from_profile(profile, secrets)?;
    let first = dialer.open()?;
    let ranged_read = first.rest;
    Ok(Arc::new(FtpFs {
        dialer: Arc::new(dialer),
        gate: Gate::new(first),
        no_rename: Arc::new(AtomicBool::new(false)),
        ranged_read,
    }))
}

struct FtpFs {
    dialer: Arc<Dialer>,
    gate: Arc<Gate<Session>>,
    no_rename: Arc<AtomicBool>,
    ranged_read: bool,
}

impl FtpFs {
    fn lease(&self) -> FsResult<Lease<Session>> {
        self.gate.acquire(|| self.dialer.open())
    }

    fn stream_lease(&self) -> FsResult<Lease<Session>> {
        self.gate.acquire_within(STREAM_WAIT, || self.dialer.open())
    }

    fn with_session<T>(&self, op: impl FnOnce(&mut Session) -> FsResult<T>) -> FsResult<T> {
        let mut lease = self.lease()?;
        let result = op(&mut lease);
        lease.track(result)
    }

    fn busy_or_lost(&self) -> FsResult<()> {
        if self.gate.in_use() {
            return Ok(());
        }
        Err(FsError::Connection("not connected".to_owned()))
    }

    fn require_rename(&self) -> FsResult<()> {
        if self.no_rename.load(Ordering::Relaxed) {
            return Err(FsError::Unsupported);
        }
        Ok(())
    }
}

fn stat_of(meta: Meta) -> Stat {
    Stat {
        kind: meta.kind,
        size: meta.size,
        modified: meta.modified,
        created: None,
        mode: None,
    }
}

const ROOT_STAT: Stat = Stat {
    kind: EntryKind::Dir,
    size: None,
    modified: None,
    created: None,
    mode: None,
};

impl FileSystem for FtpFs {
    /// Rename is off for the user (moves are copy and delete); uploads still need it internally,
    /// so a server that rejects RNFR/RNTO turns the whole connection read-only.
    fn caps(&self) -> Caps {
        Caps {
            writable: !self.no_rename.load(Ordering::Relaxed),
            ranged_read: self.ranged_read,
            max_streams: Some(gate::SESSIONS),
            ..Caps::NONE
        }
    }

    fn list(&self, path: &RemotePath) -> FsResult<Listing> {
        let entries = self.with_session(|s| s.list_dir(&server_path(&s.base, path)))?;
        to_listing(&entries)
    }

    fn stat(&self, path: &RemotePath) -> FsResult<Stat> {
        if path.is_root() {
            return Ok(ROOT_STAT);
        }
        let meta = self.with_session(|s| s.entry(&server_path(&s.base, path)))?;
        meta.map(stat_of).ok_or(FsError::NotFound)
    }

    fn open_read(&self, path: &RemotePath, range: ByteRange) -> FsResult<Box<dyn Read + Send>> {
        let lease = self.stream_lease()?;
        let remote = server_path(&lease.base, path);
        Ok(Box::new(read::open(lease, &remote, range)?))
    }

    fn create_new(&self, path: &RemotePath, _len_hint: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
        self.require_rename()?;
        let lease = self.stream_lease()?;
        let remote = server_path(&lease.base, path);
        write::create(
            lease,
            remote,
            Arc::clone(&self.no_rename),
            Arc::clone(&self.dialer),
        )
    }

    fn mkdir(&self, path: &RemotePath) -> FsResult<()> {
        self.with_session(|s| s.make_dir(&server_path(&s.base, path)))
    }

    fn rename(&self, _from: &RemotePath, _to: &RemotePath) -> FsResult<()> {
        Err(FsError::Unsupported)
    }

    fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
        self.with_session(|s| {
            let remote = server_path(&s.base, path);
            match mode {
                RemoveMode::File => s.remove_file(&remote),
                RemoveMode::EmptyDir => s.remove_dir(&remote),
                RemoveMode::Tree => s.remove_tree(&remote),
            }
        })
    }

    /// An operation in flight is activity enough, so a busy connection counts as alive.
    fn keep_alive(&self) -> FsResult<()> {
        let idle = self.gate.take_idle();
        if idle.is_empty() {
            return self.busy_or_lost();
        }
        idle.into_iter().try_for_each(|mut lease| {
            let result = lease.ftp.noop().map_err(error::from_ftp);
            lease.track(result)
        })
    }
}
