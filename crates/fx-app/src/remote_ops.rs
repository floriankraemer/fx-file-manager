//! Delete, rename and new folder on a server, with the same notices as on this machine.

use crate::ops::{self, Outcome, create_folder_with, rename_with};
use crate::remote_paths::remote_of;
use fx_core::{EntryKind, FileSystem, FsError, RemoveMode};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) fn delete(fs: Arc<dyn FileSystem>, paths: Vec<PathBuf>, permanent: bool) -> Outcome {
    ops::delete(&paths, permanent, |path| remove(fs.as_ref(), path))
}

pub(crate) fn rename(fs: Arc<dyn FileSystem>, from: PathBuf, to: PathBuf) -> Outcome {
    rename_with(&from, &to, |from, to| move_entry(fs.as_ref(), from, to))
}

pub(crate) fn create_folder(fs: Arc<dyn FileSystem>, path: PathBuf) -> Outcome {
    create_folder_with(path, |path| make_dir(fs.as_ref(), path))
}

fn remove(fs: &dyn FileSystem, path: &Path) -> Result<(), String> {
    let remote = remote_of(path).ok_or_else(|| crate::t("error.unknown_server").to_owned())?;
    let stat = fs.stat(&remote.path).map_err(|e| e.to_string())?;
    let mode = if stat.kind == EntryKind::Dir {
        RemoveMode::Tree
    } else {
        RemoveMode::File
    };
    fs.remove(&remote.path, mode).map_err(|e| e.to_string())
}

fn move_entry(fs: &dyn FileSystem, from: &Path, to: &Path) -> io::Result<()> {
    let (Some(from), Some(to)) = (remote_of(from), remote_of(to)) else {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    };
    fs.rename(&from.path, &to.path).map_err(io_error)
}

fn make_dir(fs: &dyn FileSystem, path: &Path) -> io::Result<()> {
    let Some(remote) = remote_of(path) else {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    };
    fs.mkdir(&remote.path).map_err(io_error)
}

fn io_error(e: FsError) -> io::Error {
    match e {
        FsError::AlreadyExists => io::Error::from(io::ErrorKind::AlreadyExists),
        FsError::Io(e) => e,
        other => io::Error::other(other.to_string()),
    }
}
