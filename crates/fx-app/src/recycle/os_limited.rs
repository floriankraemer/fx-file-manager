//! Windows and freedesktop trashes: list what is there after deleting and match it to the deleted paths.

use super::{TrashBackend, TrashRef, Trashed, resolve};
use ::trash::{TrashItem, os_limited};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) struct System;

impl TrashBackend for System {
    fn trash(&self, paths: &[PathBuf]) -> Vec<io::Result<Trashed>> {
        let since = unix_seconds();
        let deleted: Vec<io::Result<()>> = paths.iter().map(|path| delete(path)).collect();
        let keys: Vec<PathBuf> = paths
            .iter()
            .zip(&deleted)
            .filter(|(_, result)| result.is_ok())
            .map(|(path, _)| listed_path(path))
            .collect();
        let mut resolved = resolve_all(&keys, since).into_iter();
        deleted
            .into_iter()
            .map(|result| result.map(|()| resolved.next().unwrap_or(Trashed::Unreliable)))
            .collect()
    }

    fn restore(&self, items: &[TrashRef]) -> Vec<io::Result<()>> {
        items
            .iter()
            .map(|item| os_limited::restore_all([trash_item(item)]).map_err(into_io))
            .collect()
    }
}

fn delete(path: &Path) -> io::Result<()> {
    ::trash::delete(path).map_err(into_io)
}

fn into_io(err: ::trash::Error) -> io::Error {
    io::Error::other(err.to_string())
}

fn unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// A single listing serves the whole batch; a listing that fails leaves every path unresolved.
fn resolve_all(keys: &[PathBuf], since: i64) -> Vec<Trashed> {
    if keys.is_empty() {
        return Vec::new();
    }
    let Ok(listing) = os_limited::list() else {
        return vec![Trashed::Unreliable; keys.len()];
    };
    resolve(keys, listing.iter().map(trash_ref).collect(), since)
}

/// The freedesktop trash records the parent with symlinks resolved.
#[cfg(not(windows))]
fn listed_path(path: &Path) -> PathBuf {
    let parent = path.parent().and_then(|parent| parent.canonicalize().ok());
    match (parent, path.file_name()) {
        (Some(parent), Some(name)) => parent.join(name),
        _ => path.to_path_buf(),
    }
}

#[cfg(windows)]
fn listed_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

fn trash_ref(item: &TrashItem) -> TrashRef {
    TrashRef {
        original: item.original_path(),
        id: item.id.clone(),
        deleted_at: item.time_deleted,
    }
}

fn trash_item(item: &TrashRef) -> TrashItem {
    TrashItem {
        id: item.id.clone(),
        name: item.original.file_name().unwrap_or_default().to_owned(),
        original_parent: item
            .original
            .parent()
            .unwrap_or(Path::new(""))
            .to_path_buf(),
        time_deleted: item.deleted_at,
    }
}
