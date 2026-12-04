//! Remote locations carried as paths.
//!
//! The UI hands the explorer plain `Path`s for every file operation. A remote entry travels as its URL
//! (`sftp://server/dir/file`), which `Location::parse` reads back, so the operations need no second set of
//! signatures and a remote path can never be mistaken for a local one.

use fx_core::{Location, ProviderKind, RemoteLocation};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The path form of `location`: the local path itself, or the URL of a remote one.
pub(crate) fn path_of(location: &Location) -> PathBuf {
    match location {
        Location::Local(path) => path.clone(),
        Location::Remote(remote) => PathBuf::from(remote.to_string()),
    }
}

/// The remote location `path` spells, if it is a URL of a known scheme.
pub(crate) fn remote_of(path: &Path) -> Option<RemoteLocation> {
    let text = path.to_str()?;
    let (scheme, _) = text.split_once("://")?;
    ProviderKind::from_scheme(scheme)?;
    match Location::parse(&with_url_separators(text)).ok()? {
        Location::Remote(remote) => Some(remote),
        Location::Local(_) => None,
    }
}

/// Names are escaped in the URL, so a backslash is never part of one: it is the separator `Path::join` inserts on Windows.
fn with_url_separators(text: &str) -> String {
    if cfg!(windows) {
        return text.replace('\\', "/");
    }
    text.to_owned()
}

pub(crate) fn location_of(path: &Path) -> Location {
    remote_of(path).map_or_else(|| Location::Local(path.to_path_buf()), Location::Remote)
}

pub fn is_remote_path(path: &Path) -> bool {
    remote_of(path).is_some()
}

/// The path of the entry `name` in the folder `folder`, which names it exactly: use this, not `Path::join`, for a name
/// that may sit in a remote folder.
pub fn entry_path(folder: &Path, name: &OsStr) -> PathBuf {
    child_of(&location_of(folder), name).map_or_else(|| folder.join(name), |at| path_of(&at))
}

/// The entry `name` in the folder `folder`. `None` for a remote name that cannot be a path segment.
pub(crate) fn child_of(folder: &Location, name: &OsStr) -> Option<Location> {
    match folder {
        Location::Local(path) => Some(Location::Local(path.join(name))),
        Location::Remote(remote) => Some(Location::Remote(RemoteLocation {
            path: remote.path.child(name.to_str()?).ok()?,
            ..remote.clone()
        })),
    }
}
