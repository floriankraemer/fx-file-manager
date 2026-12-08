//! Delete, rename and new folder on a server, with the same notices as on this machine.

use crate::ops::{self, Outcome, create_folder_with, remote_fs, rename_with};
use crate::remote_paths::remote_of;
use crate::undo::{Direction, UndoEntry};
use fx_core::{EntryKind, FileSystem, RemoveMode};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) fn delete(fs: Arc<dyn FileSystem>, paths: Vec<PathBuf>, permanent: bool) -> Outcome {
    ops::delete(&paths, permanent, |path| remove(fs.as_ref(), path))
}

pub(crate) fn rename(fs: Arc<dyn FileSystem>, from: PathBuf, to: PathBuf) -> Outcome {
    rename_with(&from, &to, |from, to| {
        remote_fs::rename(fs.as_ref(), from, to)
    })
}

pub(crate) fn create_folder(fs: Arc<dyn FileSystem>, path: PathBuf) -> Outcome {
    create_folder_with(path, |path| remote_fs::make_dir(fs.as_ref(), path))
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

/// Takes back or redoes `entry` on the connection it was recorded on.
pub(crate) fn replay(fs: Arc<dyn FileSystem>, entry: UndoEntry, direction: Direction) -> Outcome {
    ops::apply_remote(&entry, direction, fs.as_ref())
}
