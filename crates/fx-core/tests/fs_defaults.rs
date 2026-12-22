//! The defaults of the `FileSystem` trait, through a provider that implements only what it must.

use fx_core::{
    ByteRange, Caps, EntryKind, FileSystem, FsError, FsResult, FsWriter, Listing, RemotePath,
    RemoveMode, Stat, move_no_replace,
};
use std::io::Read;

/// Only `stat` and `server_move` answer; the rest is never called or keeps the trait default.
struct Stub {
    stat: fn() -> FsResult<()>,
}

impl FileSystem for Stub {
    fn caps(&self) -> Caps {
        Caps::NONE
    }
    fn list(&self, _: &RemotePath) -> FsResult<Listing> {
        unimplemented!()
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
        unimplemented!()
    }
    fn create_new(&self, _: &RemotePath, _: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
        unimplemented!()
    }
    fn mkdir(&self, _: &RemotePath) -> FsResult<()> {
        unimplemented!()
    }
    fn rename(&self, _: &RemotePath, _: &RemotePath) -> FsResult<()> {
        unimplemented!()
    }
    fn remove(&self, _: &RemotePath, _: RemoveMode) -> FsResult<()> {
        unimplemented!()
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
fn optional_operations_are_unsupported_by_default() {
    let fs = Stub { stat: || Ok(()) };
    let path = RemotePath::new("/a").unwrap();
    assert!(fs.keep_alive().is_ok());
    let refused = [
        fs.server_copy(&path, &path),
        fs.set_permissions(&path, 0o644),
    ];
    for result in refused {
        assert!(matches!(result, Err(FsError::Unsupported)));
    }
}
