//! The top-level items a transfer completed, so the caller can undo them.

use std::path::PathBuf;
use std::time::SystemTime;

/// How a completed item reached its destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Completion {
    /// A same-volume move: the item itself now lives at the destination.
    Renamed,
    Copied,
    /// A cross-volume move: copied, then the verified source was removed.
    CopiedAndRemoved,
}

/// One top-level item that was placed completely: `dst` is its real name, after any conflict renaming.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletedItem {
    pub src: PathBuf,
    pub dst: PathBuf,
    pub how: Completion,
    /// Of the destination right after the copy; zero and `None` for a rename.
    pub size: u64,
    pub mtime: Option<SystemTime>,
}
