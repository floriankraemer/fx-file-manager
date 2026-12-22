//! Windows and freedesktop trashes: list what is there after deleting and match it to the deleted paths.

use super::{TrashBackend, TrashRef, Trashed, resolve};
use ::trash::{Error, TrashItem, os_limited};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) struct System;

impl TrashBackend for System {
    fn trash(&self, paths: &[PathBuf]) -> Vec<io::Result<Trashed>> {
        trash_with(paths, delete, os_limited::list)
    }

    fn restore(&self, items: &[TrashRef]) -> Vec<io::Result<()>> {
        restore_with(items, |item| os_limited::restore_all([item]))
    }
}

fn trash_with(
    paths: &[PathBuf],
    delete: impl Fn(&Path) -> io::Result<()>,
    list: impl FnOnce() -> Result<Vec<TrashItem>, Error>,
) -> Vec<io::Result<Trashed>> {
    let since = unix_seconds();
    let deleted: Vec<io::Result<()>> = paths.iter().map(|path| delete(path)).collect();
    let keys: Vec<PathBuf> = paths
        .iter()
        .zip(&deleted)
        .filter(|(_, result)| result.is_ok())
        .map(|(path, _)| listed_path(path))
        .collect();
    let mut resolved = resolve_all(&keys, since, list).into_iter();
    deleted
        .into_iter()
        .map(|result| result.map(|()| resolved.next().unwrap_or(Trashed::Unreliable)))
        .collect()
}

fn restore_with(
    items: &[TrashRef],
    restore: impl Fn(TrashItem) -> Result<(), Error>,
) -> Vec<io::Result<()>> {
    items
        .iter()
        .map(|item| restore(trash_item(item)).map_err(into_io))
        .collect()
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
fn resolve_all(
    keys: &[PathBuf],
    since: i64,
    list: impl FnOnce() -> Result<Vec<TrashItem>, Error>,
) -> Vec<Trashed> {
    if keys.is_empty() {
        return Vec::new();
    }
    let Ok(listing) = list() else {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn unknown() -> Error {
        Error::Unknown {
            description: "no trash".to_owned(),
        }
    }

    /// An entry deleted in the far future, so it is never older than the deletion under test.
    fn listed(original: &Path) -> TrashItem {
        trash_item(&TrashRef {
            original: original.to_path_buf(),
            id: "id".into(),
            deleted_at: i64::MAX,
        })
    }

    #[test]
    fn deleted_paths_are_matched_to_their_trash_entries_and_failures_kept() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let paths = [root.join("a"), root.join("locked"), root.join("unlisted")];
        let delete = |path: &Path| {
            if path.ends_with("locked") {
                return Err(io::Error::other("locked"));
            }
            Ok(())
        };

        let results = trash_with(&paths, delete, || Ok(vec![listed(&paths[0])]));

        assert!(matches!(&results[0], Ok(Trashed::Found(item)) if item.original == paths[0]));
        assert!(results[1].is_err());
        assert!(matches!(results[2], Ok(Trashed::Unreliable)));
    }

    #[test]
    fn a_listing_that_fails_leaves_every_path_unresolved() {
        let paths = [PathBuf::from("a")];
        let results = trash_with(&paths, |_| Ok(()), || Err(unknown()));
        assert!(matches!(results[..], [Ok(Trashed::Unreliable)]));
    }

    #[test]
    fn nothing_is_listed_when_nothing_was_deleted() {
        let refuse = |_: &Path| Err(into_io(unknown()));
        let results = trash_with(&[PathBuf::from("a")], refuse, || panic!("listed"));
        assert!(results[0].is_err());
    }

    #[test]
    fn restoring_hands_each_entry_back_under_its_own_name() {
        let item = |name: &str| TrashRef {
            original: Path::new("dir").join(name),
            id: name.into(),
            deleted_at: 7,
        };
        let results = restore_with(&[item("a"), item("b")], |entry| {
            assert_eq!(entry.original_parent, Path::new("dir"));
            assert_eq!(entry.time_deleted, 7);
            if entry.name == "b" {
                return Err(unknown());
            }
            Ok(())
        });
        assert!(results[0].is_ok());
        assert!(results[1].is_err());
    }
}
