//! The operations a folder tree supports, whether it lives on this machine or behind a remote protocol.
//!
//! Providers implement [`FileSystem`] and report what they can do in [`Caps`]; the UI gates actions on it.
//! Paths are absolute [`RemotePath`]s relative to the provider's root.

mod error;
mod local;

pub use error::{FsError, FsResult};
pub use local::LocalFs;

use crate::listing::{EntryKind, Listing};
use crate::remote_path::RemotePath;
use std::io::{Read, Write};
use std::time::SystemTime;

/// What a file system supports beyond listing and reading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caps {
    /// Creating files and folders, renaming and deleting. False for read-only views.
    pub writable: bool,
    /// [`FileSystem::rename`] works in place.
    pub rename: bool,
    pub set_permissions: bool,
    /// [`FileSystem::server_copy`] and [`FileSystem::server_move`] avoid moving bytes through this machine.
    pub server_copy: bool,
    pub server_move: bool,
    /// [`FileSystem::open_read`] honours a start offset without reading the skipped bytes.
    pub ranged_read: bool,
    /// Deleting moves to a trash; otherwise deletion is permanent.
    pub trash: bool,
    /// Entries can be handed to a local program, because the bytes are already on this machine.
    pub open_with: bool,
    /// Readers and writers this file system keeps open at once; `None` when it does not limit them.
    /// Transfers never run more streams than this, or the surplus would wait on the ones holding them.
    pub max_streams: Option<usize>,
}

impl Caps {
    pub const LOCAL: Self = Self {
        writable: true,
        rename: true,
        set_permissions: cfg!(unix),
        server_copy: false,
        server_move: false,
        ranged_read: true,
        trash: true,
        open_with: true,
        max_streams: None,
    };

    /// What a connection that is not live can do: nothing that changes or reads the tree.
    pub const NONE: Self = Self {
        writable: false,
        rename: false,
        set_permissions: false,
        server_copy: false,
        server_move: false,
        ranged_read: false,
        trash: false,
        open_with: false,
        max_streams: None,
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stat {
    pub kind: EntryKind,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    /// Unix permission bits where the server reports them.
    pub mode: Option<u32>,
}

/// A window into a file: `len` bytes from `start`, or everything after `start` when `len` is `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub len: Option<u64>,
}

impl ByteRange {
    pub const FULL: Self = Self {
        start: 0,
        len: None,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveMode {
    File,
    /// Fails with an error when the folder is not empty.
    EmptyDir,
    /// The folder and everything below it.
    Tree,
}

/// A file being written. Dropping it without [`FsWriter::commit`] discards the data,
/// so providers that spool and then publish (WebDAV, S3, Drive) never expose a partial file.
pub trait FsWriter: Write + Send {
    /// Flushes and publishes the file. Consumes the writer; an error means nothing was published.
    fn commit(self: Box<Self>) -> FsResult<()>;
}

/// A hierarchy of folders and files. Implementations are shared between threads and must not block
/// other calls while one is waiting on the network.
pub trait FileSystem: Send + Sync {
    fn caps(&self) -> Caps;

    /// The direct children of a folder, in no particular order.
    fn list(&self, path: &RemotePath) -> FsResult<Listing>;

    fn stat(&self, path: &RemotePath) -> FsResult<Stat>;

    fn open_read(&self, path: &RemotePath, range: ByteRange) -> FsResult<Box<dyn Read + Send>>;

    /// Creates a file and fails with [`FsError::AlreadyExists`] when the path is taken.
    /// `len_hint` is the final size when known, for providers that must announce it up front.
    fn create_new(&self, path: &RemotePath, len_hint: Option<u64>) -> FsResult<Box<dyn FsWriter>>;

    /// Fails with [`FsError::AlreadyExists`] when the path is taken. The parent must exist.
    fn mkdir(&self, path: &RemotePath) -> FsResult<()>;

    /// Moves within this file system and never replaces an existing target.
    fn rename(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()>;

    fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()>;

    /// Called periodically while the connection is idle; a failure marks the connection lost.
    fn keep_alive(&self) -> FsResult<()> {
        Ok(())
    }

    fn server_copy(&self, _from: &RemotePath, _to: &RemotePath) -> FsResult<()> {
        Err(FsError::Unsupported)
    }

    fn server_move(&self, _from: &RemotePath, _to: &RemotePath) -> FsResult<()> {
        Err(FsError::Unsupported)
    }

    fn set_permissions(&self, _path: &RemotePath, _mode: u32) -> FsResult<()> {
        Err(FsError::Unsupported)
    }
}

/// Moves within `fs` and never replaces an existing target: a rename where the server has one, else a server-side move
/// after the target is seen to be free. The free-name check is not atomic.
pub fn move_no_replace(fs: &dyn FileSystem, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
    if fs.caps().rename {
        return fs.rename(from, to);
    }
    match fs.stat(to) {
        Ok(_) => Err(FsError::AlreadyExists),
        Err(FsError::NotFound) => fs.server_move(from, to),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only `stat` and `server_move` answer; the rest keeps the trait defaults or is unsupported.
    struct Stub {
        stat: fn() -> FsResult<()>,
    }

    impl FileSystem for Stub {
        fn caps(&self) -> Caps {
            Caps::NONE
        }
        fn list(&self, _: &RemotePath) -> FsResult<Listing> {
            Err(FsError::Unsupported)
        }
        fn stat(&self, _: &RemotePath) -> FsResult<Stat> {
            (self.stat)().map(|()| Stat {
                kind: EntryKind::File,
                size: None,
                modified: None,
                created: None,
                mode: None,
            })
        }
        fn open_read(&self, _: &RemotePath, _: ByteRange) -> FsResult<Box<dyn Read + Send>> {
            Err(FsError::Unsupported)
        }
        fn create_new(&self, _: &RemotePath, _: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
            Err(FsError::Unsupported)
        }
        fn mkdir(&self, _: &RemotePath) -> FsResult<()> {
            Err(FsError::Unsupported)
        }
        fn rename(&self, _: &RemotePath, _: &RemotePath) -> FsResult<()> {
            Err(FsError::Unsupported)
        }
        fn remove(&self, _: &RemotePath, _: RemoveMode) -> FsResult<()> {
            Err(FsError::Unsupported)
        }
        fn server_move(&self, _: &RemotePath, _: &RemotePath) -> FsResult<()> {
            Ok(())
        }
    }

    fn moved(stat: fn() -> FsResult<()>) -> FsResult<()> {
        let path = RemotePath::new("/a").unwrap();
        move_no_replace(&Stub { stat }, &path, &path)
    }

    #[test]
    fn without_rename_a_move_needs_a_free_target() {
        assert!(moved(|| Err(FsError::NotFound)).is_ok());
        assert!(matches!(moved(|| Ok(())), Err(FsError::AlreadyExists)));
        assert!(matches!(
            moved(|| Err(FsError::PermissionDenied)),
            Err(FsError::PermissionDenied)
        ));
    }

    #[test]
    fn the_stub_refuses_everything_else() {
        let fs = Stub { stat: || Ok(()) };
        let path = RemotePath::new("/a").unwrap();
        let refused = [
            fs.list(&path).err(),
            fs.open_read(&path, ByteRange::FULL).err(),
            fs.create_new(&path, None).err(),
            fs.mkdir(&path).err(),
            fs.rename(&path, &path).err(),
            fs.remove(&path, RemoveMode::File).err(),
        ];
        for error in refused {
            assert!(matches!(error, Some(FsError::Unsupported)));
        }
    }

    #[test]
    fn optional_operations_are_unsupported_by_default() {
        let fs = Stub { stat: || Ok(()) };
        let path = RemotePath::new("/a").unwrap();
        assert!(fs.keep_alive().is_ok());
        assert!(matches!(
            fs.server_copy(&path, &path),
            Err(FsError::Unsupported)
        ));
        assert!(matches!(
            fs.set_permissions(&path, 0o644),
            Err(FsError::Unsupported)
        ));
    }
}
