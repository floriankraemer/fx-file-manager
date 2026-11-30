//! Limits on what an archive may expand to.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Total uncompressed bytes; free space at the destination (less a margin) caps it further.
    pub max_total_bytes: u64,
    pub max_entries: u64,
    /// Uncompressed to compressed size, checked past the first MiB.
    pub max_ratio: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_total_bytes: 64 << 30,
            max_entries: 1_000_000,
            max_ratio: 1000,
        }
    }
}
