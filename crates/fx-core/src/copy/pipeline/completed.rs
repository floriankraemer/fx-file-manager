//! Which top-level items finished completely, and where they ended up.

use super::{ItemState, lock};
use crate::copy::{CompletedItem, Completion, Op, Request};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where a top-level item was placed, noted by the code that places it.
#[derive(Clone, Debug, Default)]
pub(super) enum Landing {
    #[default]
    Unknown,
    Renamed(PathBuf),
    /// Created under a name that was free (or made free by keeping both).
    Fresh(PathBuf),
    /// Merged into or written over something that existed: not reversible by removing it.
    Replaced,
}

impl ItemState {
    pub(super) fn land(&self, landing: Landing) {
        *lock(&self.landing) = landing;
    }

    fn landing(&self) -> Landing {
        lock(&self.landing).clone()
    }
}

/// The items that finished completely, in request order. A cancelled run keeps only its renames:
/// they are atomic, while a copy may have been cut off anywhere.
pub(super) fn completed(
    req: &Request,
    items: &[Arc<ItemState>],
    cancelled: bool,
) -> Vec<CompletedItem> {
    let finished = |(item, state): (&crate::copy::Item, &Arc<ItemState>)| match state.landing() {
        Landing::Renamed(dst) => Some(renamed(&item.src, dst)),
        Landing::Fresh(dst) if !cancelled && state.clean() => copied(req.op, &item.src, dst),
        _ => None,
    };
    req.items.iter().zip(items).filter_map(finished).collect()
}

fn renamed(src: &Path, dst: PathBuf) -> CompletedItem {
    CompletedItem {
        src: src.to_path_buf(),
        dst,
        how: Completion::Renamed,
        size: 0,
        mtime: None,
    }
}

fn copied(op: Op, src: &Path, dst: PathBuf) -> Option<CompletedItem> {
    let how = match op {
        Op::Copy => Completion::Copied,
        Op::Move if fs::symlink_metadata(src).is_err() => Completion::CopiedAndRemoved,
        Op::Move => return None,
    };
    let meta = fs::symlink_metadata(&dst).ok()?;
    Some(CompletedItem {
        src: src.to_path_buf(),
        dst,
        how,
        size: meta.len(),
        mtime: meta.modified().ok(),
    })
}
