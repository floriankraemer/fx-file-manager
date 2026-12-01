use fx_core::ArchiveLimits;
use serde::{Deserialize, Serialize};

/// Protection against archive bombs while extracting. Edited in `settings.toml` only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArchiveSettings {
    /// Most uncompressed data one extraction writes, in GiB.
    pub max_total_gib: u64,
    /// Most entries one archive may hold.
    pub max_entries: u64,
    /// Highest accepted uncompressed to compressed size.
    pub max_ratio: u64,
}

impl Default for ArchiveSettings {
    fn default() -> Self {
        let limits = ArchiveLimits::default();
        Self {
            max_total_gib: limits.max_total_bytes >> 30,
            max_entries: limits.max_entries,
            max_ratio: limits.max_ratio,
        }
    }
}

impl ArchiveSettings {
    pub(crate) fn limits(&self) -> ArchiveLimits {
        ArchiveLimits {
            max_total_bytes: self.max_total_gib.saturating_mul(1 << 30),
            max_entries: self.max_entries,
            max_ratio: self.max_ratio,
            ..ArchiveLimits::default()
        }
    }
}
