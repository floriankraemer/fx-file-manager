//! Collects what goes into a new archive. Links are recorded, never followed.

use crate::copy::Shared;
use crate::copy::progress::{ErrorOp, Progress};
use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};

pub(super) struct Found {
    pub(super) path: PathBuf,
    /// Path inside the archive.
    pub(super) name: PathBuf,
    pub(super) meta: Metadata,
}

/// The trees under `sources` in name order, without the files in `exclude` (canonical paths).
pub(super) fn collect(
    sources: &[PathBuf],
    exclude: &[PathBuf],
    shared: &Shared,
) -> io::Result<Vec<Found>> {
    let mut found = Vec::new();
    let mut pending: Vec<(PathBuf, PathBuf)> = sources
        .iter()
        .rev()
        .map(|path| {
            let name = path.file_name().unwrap_or(OsStr::new("root"));
            (path.clone(), PathBuf::from(name))
        })
        .collect();
    while let Some((path, name)) = pending.pop() {
        shared.checkpoint()?;
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) => {
                shared.record(&path, ErrorOp::List, &e, false);
                continue;
            }
        };
        if excluded(&path, exclude) || refused(&path, &name, shared) {
            continue;
        }
        if meta.is_dir() {
            push_children(&path, &name, &mut pending, shared);
        } else if meta.is_file() {
            Progress::add(&shared.progress.files_total, 1);
            Progress::add(&shared.progress.bytes_total, meta.len());
        } else if !meta.is_symlink() {
            skip_special(&path, shared);
            continue;
        }
        found.push(Found { path, name, meta });
    }
    Ok(found)
}

fn excluded(path: &Path, exclude: &[PathBuf]) -> bool {
    let named = exclude.iter().any(|x| x.file_name() == path.file_name());
    named && fs::canonicalize(path).is_ok_and(|p| exclude.contains(&p))
}

/// Extraction reads `\` as a separator, so such a Unix name would not come back.
fn refused(path: &Path, name: &Path, shared: &Shared) -> bool {
    let backslash = cfg!(unix)
        && name
            .file_name()
            .is_some_and(|n| n.as_encoded_bytes().contains(&b'\\'));
    if backslash {
        let e = io::Error::new(io::ErrorKind::InvalidData, "name contains a backslash");
        shared.record(path, ErrorOp::Copy, &e, false);
    }
    backslash
}

/// Pushed in reverse, so they are popped in name order.
fn push_children(path: &Path, name: &Path, pending: &mut Vec<(PathBuf, PathBuf)>, shared: &Shared) {
    let children = fs::read_dir(path).and_then(|dir| {
        dir.map(|e| e.map(|e| e.file_name()))
            .collect::<io::Result<Vec<_>>>()
    });
    let mut children = children.unwrap_or_else(|e| {
        shared.record(path, ErrorOp::List, &e, false);
        Vec::new()
    });
    children.sort_unstable_by(|a, b| b.cmp(a));
    pending.extend(children.iter().map(|c| (path.join(c), name.join(c))));
}

fn skip_special(path: &Path, shared: &Shared) {
    Progress::add(&shared.progress.skipped, 1);
    let e = io::Error::new(io::ErrorKind::Unsupported, "special files are not archived");
    shared.record(path, ErrorOp::Unsupported, &e, true);
}
