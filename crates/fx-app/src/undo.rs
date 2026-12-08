//! Undo and redo of local file operations: what each operation records and how it is taken back.

mod apply;
mod history;

pub(crate) use apply::apply;
pub(crate) use history::History;

use crate::ops::display_name;
use fx_core::{Op, Summary};
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Undo,
    Redo,
}

/// A copy as it was right after the transfer, to tell later whether it was touched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Created {
    pub(crate) path: PathBuf,
    pub(crate) size: u64,
    pub(crate) mtime: Option<SystemTime>,
}

/// A finished operation that can be taken back. Applying an entry yields the entry that takes that back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UndoEntry {
    Rename {
        from: PathBuf,
        to: PathBuf,
    },
    /// Pairs are (old path, new path).
    BulkRename {
        pairs: Vec<(PathBuf, PathBuf)>,
    },
    CreatedFolder {
        path: PathBuf,
    },
    /// What undoing `CreatedFolder` leaves behind, so that it can be redone.
    RemovedFolder {
        path: PathBuf,
    },
    /// Pairs are (original path, final path); the final name may differ after a conflict rename.
    Moved {
        pairs: Vec<(PathBuf, PathBuf)>,
    },
    Copied {
        created: Vec<Created>,
    },
}

impl UndoEntry {
    /// What a finished local transfer completed, or nothing if no item did.
    pub(crate) fn from_summary(summary: &Summary) -> Option<Self> {
        if summary.completed.is_empty() {
            return None;
        }
        let done = summary.completed.iter();
        Some(match summary.op {
            Op::Move => Self::Moved {
                pairs: done.map(|c| (c.src.clone(), c.dst.clone())).collect(),
            },
            Op::Copy => Self::Copied {
                created: done
                    .map(|c| Created {
                        path: c.dst.clone(),
                        size: c.size,
                        mtime: c.mtime,
                    })
                    .collect(),
            },
        })
    }

    /// The operation as the opposite action records it. `None` for a copy: it has no counterpart yet.
    pub(crate) fn mirrored(&self) -> Option<Self> {
        let swapped = |pairs: &[(PathBuf, PathBuf)]| {
            pairs
                .iter()
                .rev()
                .map(|(a, b)| (b.clone(), a.clone()))
                .collect()
        };
        Some(match self {
            Self::Rename { from, to } => Self::Rename {
                from: to.clone(),
                to: from.clone(),
            },
            Self::BulkRename { pairs } => Self::BulkRename {
                pairs: swapped(pairs),
            },
            Self::CreatedFolder { path } => Self::RemovedFolder { path: path.clone() },
            Self::RemovedFolder { path } => Self::CreatedFolder { path: path.clone() },
            Self::Moved { pairs } => Self::Moved {
                pairs: swapped(pairs),
            },
            Self::Copied { .. } => return None,
        })
    }

    /// "Rename a.txt to b.txt", "Move 3 items": the operation in words.
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Rename { from, to } => crate::tr(
                "undo.rename",
                &[("from", &display_name(from)), ("to", &display_name(to))],
            ),
            Self::BulkRename { pairs } => crate::tn("undo.bulk_rename", pairs.len() as u64, &[]),
            Self::CreatedFolder { path } => {
                crate::tr("undo.create_folder", &[("name", &display_name(path))])
            }
            Self::RemovedFolder { path } => {
                crate::tr("undo.remove_folder", &[("name", &display_name(path))])
            }
            Self::Moved { pairs } => counted("undo.move", pairs.iter().map(|(from, _)| from)),
            Self::Copied { created } => counted("undo.copy", created.iter().map(|c| &c.path)),
        }
    }
}

/// A plural label that names the item when there is only one.
fn counted<'a>(key: &'static str, paths: impl ExactSizeIterator<Item = &'a PathBuf>) -> String {
    let count = paths.len() as u64;
    let first = paths.map(|p| display_name(p)).next().unwrap_or_default();
    crate::tn(key, count, &[("name", &first)])
}
