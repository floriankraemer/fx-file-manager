//! macOS trash: `NSFileManager` reports where an item landed, so nothing has to be searched for.

use super::{TrashBackend, TrashRef, Trashed};
use fx_core::rename_no_replace;
use objc2_foundation::{NSFileManager, NSString, NSURL};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

pub(super) struct System;

impl TrashBackend for System {
    fn trash(&self, paths: &[PathBuf]) -> Vec<io::Result<Trashed>> {
        paths.iter().map(|path| trash_one(path)).collect()
    }

    fn restore(&self, items: &[TrashRef]) -> Vec<io::Result<()>> {
        items
            .iter()
            .map(|item| rename_no_replace(Path::new(&item.id), &item.original))
            .collect()
    }
}

fn trash_one(path: &Path) -> io::Result<Trashed> {
    let text = path
        .to_str()
        .ok_or_else(|| io::Error::other("the path is not valid UTF-8"))?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    let mut landed = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut landed))
        .map_err(|err| io::Error::other(err.localizedDescription().to_string()))?;
    let in_trash = landed.and_then(|url| url.path());
    Ok(in_trash.map_or(Trashed::Unreliable, |in_trash| {
        Trashed::Found(TrashRef {
            original: path.to_path_buf(),
            id: OsString::from(in_trash.to_string()),
            deleted_at: 0,
        })
    }))
}
