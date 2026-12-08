//! The OS trash behind a trait, so that undo can be tested without touching the real one.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
mod os_limited;
#[cfg(any(not(target_os = "macos"), test))]
mod resolve;

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;

/// One item in the trash and where it came from. `id` is whatever the backend needs to find it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TrashRef {
    pub(crate) original: PathBuf,
    pub(crate) id: OsString,
    pub(crate) deleted_at: i64,
}

/// What became of a path that was moved to the trash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Trashed {
    Found(TrashRef),
    /// Several trash items fit the path equally well, so none may be restored for it.
    Unreliable,
}

pub(crate) trait TrashBackend: Send + Sync {
    /// Moves each path to the trash. One result per path, in order.
    fn trash(&self, paths: &[PathBuf]) -> Vec<io::Result<Trashed>>;

    /// Puts each item back at its original path without replacing anything. One result per item, in order.
    fn restore(&self, items: &[TrashRef]) -> Vec<io::Result<()>>;
}

pub(crate) fn system() -> &'static dyn TrashBackend {
    #[cfg(target_os = "macos")]
    return &macos::System;
    #[cfg(not(target_os = "macos"))]
    return &os_limited::System;
}

#[cfg(test)]
pub(crate) mod fake;

#[cfg(any(not(target_os = "macos"), test))]
pub(crate) use resolve::resolve;
