//! Capacity of a volume for the sidebar: one cheap call, and only for volumes where that call is safe.

use crate::storage::StorageKind;
use crate::volume::{FsKind, VolumeInfo};
use std::path::Path;

/// A volume is low on space when less than one in this many bytes is free (10%).
const LOW_SPACE_DIVISOR: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpaceInfo {
    pub total: u64,
    /// Bytes available to the current user.
    pub free: u64,
}

impl SpaceInfo {
    /// Share of the volume that is in use, `0.0..=1.0`. An empty volume counts as unused.
    pub fn used_fraction(&self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        let used = self.total.saturating_sub(self.free);
        (used as f64 / self.total as f64) as f32
    }

    pub fn is_low(&self) -> bool {
        self.total > 0 && self.free < self.total / LOW_SPACE_DIVISOR
    }
}

/// Whether asking this volume for its capacity is local and cannot hang.
/// Network and FUSE mounts are never asked: a dead one would stall the probe.
/// A volume that could not be classified is skipped too, which also covers optical drives without media.
pub fn is_probe_eligible(volume: &VolumeInfo) -> bool {
    let remote_fs = matches!(volume.fs, FsKind::Nfs | FsKind::Smb | FsKind::Fuse);
    let known_local = !matches!(
        volume.storage,
        StorageKind::Network | StorageKind::Remote | StorageKind::Unknown
    );
    known_local && !remote_fs
}

#[cfg(test)]
mod tests;

/// Capacity of the volume holding `path`, or `None` when it is not eligible or the call fails.
pub fn probe_free_space(path: &Path) -> Option<SpaceInfo> {
    is_probe_eligible(&crate::volume_info(path)).then_some(())?;
    crate::sys::capacity(path)
}
