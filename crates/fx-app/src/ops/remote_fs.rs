//! File operations on a server addressed by the paths the UI hands around, reported as I/O errors like local ones.

use crate::remote_paths::remote_of;
use fx_core::{FileSystem, FsError, RemotePath, RemoveMode, move_no_replace};
use std::io;
use std::path::Path;

pub(crate) fn io_error(e: FsError) -> io::Error {
    match e {
        FsError::AlreadyExists => io::Error::from(io::ErrorKind::AlreadyExists),
        FsError::NotFound => io::Error::from(io::ErrorKind::NotFound),
        FsError::Io(e) => e,
        other => io::Error::other(other.to_string()),
    }
}

fn on_server(path: &Path) -> io::Result<RemotePath> {
    remote_of(path)
        .map(|remote| remote.path)
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))
}

/// Never replaces an existing entry.
pub(crate) fn rename(fs: &dyn FileSystem, from: &Path, to: &Path) -> io::Result<()> {
    move_no_replace(fs, &on_server(from)?, &on_server(to)?).map_err(io_error)
}

pub(crate) fn make_dir(fs: &dyn FileSystem, path: &Path) -> io::Result<()> {
    fs.mkdir(&on_server(path)?).map_err(io_error)
}

/// Fails when the folder is not empty.
pub(crate) fn remove_empty_dir(fs: &dyn FileSystem, path: &Path) -> io::Result<()> {
    fs.remove(&on_server(path)?, RemoveMode::EmptyDir)
        .map_err(io_error)
}

#[cfg(test)]
mod edge_tests {
    use super::*;
    use fx_core::FsError;

    #[test]
    fn server_errors_keep_the_kind_the_replay_code_looks_at() {
        let kind = |e| io_error(e).kind();
        assert_eq!(kind(FsError::AlreadyExists), io::ErrorKind::AlreadyExists);
        assert_eq!(kind(FsError::NotFound), io::ErrorKind::NotFound);
        let refused = io::Error::from(io::ErrorKind::PermissionDenied);
        assert_eq!(kind(FsError::Io(refused)), io::ErrorKind::PermissionDenied);
        let other = io_error(FsError::PermissionDenied);
        assert_eq!(other.kind(), io::ErrorKind::Other);
        assert_eq!(other.to_string(), FsError::PermissionDenied.to_string());
    }

    #[test]
    fn a_local_path_is_not_on_a_server() {
        let err = on_server(Path::new("local.txt")).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }
}
