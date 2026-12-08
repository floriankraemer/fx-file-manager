//! Moving local items to the OS trash and remembering how to get them back.

use super::{Outcome, delete, plain};
use crate::recycle::{TrashBackend, TrashRef, Trashed};
use crate::undo::UndoEntry;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

/// Trashes every path; what succeeded can be undone, unless the trash cannot tell which item is which.
pub(super) fn trash_local(paths: &[PathBuf], backend: &dyn TrashBackend) -> Outcome {
    let results = backend.trash(paths);
    let by_path: HashMap<&Path, &io::Result<Trashed>> =
        paths.iter().map(PathBuf::as_path).zip(&results).collect();
    let mut outcome = delete(paths, false, |path| match by_path[path] {
        Ok(_) => Ok(()),
        Err(err) => Err(plain(err)),
    });
    let (found, unreliable) = split(results);
    if unreliable {
        outcome.notice.text = format!("{} {}", outcome.notice.text, crate::t("undo.unreliable"));
    } else if !found.is_empty() {
        outcome.undo = Some(UndoEntry::Trashed { items: found });
    }
    outcome
}

fn split(results: Vec<io::Result<Trashed>>) -> (Vec<TrashRef>, bool) {
    let mut found = Vec::new();
    let mut unreliable = false;
    for trashed in results.into_iter().flatten() {
        match trashed {
            Trashed::Found(item) => found.push(item),
            Trashed::Unreliable => unreliable = true,
        }
    }
    (found, unreliable)
}
