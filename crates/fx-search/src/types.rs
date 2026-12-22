//! What a search reports: hits and folders it could not read.

use fx_core::EntryKind;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub path: PathBuf,
    pub kind: EntryKind,
    /// The entry is hidden itself, or sits below a folder whose name starts with a dot.
    pub hidden: bool,
}

/// A folder the search could not read, with the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadableFolder {
    pub path: PathBuf,
    pub error: String,
}

#[derive(Debug)]
pub enum SearchEvent {
    /// Matches of one batch; never empty.
    Hits(Vec<Hit>),
    Unreadable(UnreadableFolder),
}
