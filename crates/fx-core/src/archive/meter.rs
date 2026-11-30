//! Extraction limits and the counting that enforces them.

use crate::copy::Shared;
use std::cell::Cell;
use std::io::{self, Read};
use std::rc::Rc;
use std::sync::Arc;
use std::{error, fmt};

/// Below this much output a high compression ratio is harmless.
const RATIO_FLOOR: u64 = 1024 * 1024;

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

/// The error that aborts an extraction and removes its output.
#[derive(Debug)]
struct LimitExceeded(String);

impl fmt::Display for LimitExceeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "extraction stopped: {}", self.0)
    }
}

impl error::Error for LimitExceeded {}

pub(super) fn limit(what: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, LimitExceeded(what))
}

pub(super) fn is_limit(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<LimitExceeded>())
}

pub(super) fn check_ratio(output: u64, compressed: u64, max_ratio: u64) -> io::Result<()> {
    if output > RATIO_FLOOR && output > compressed.saturating_mul(max_ratio) {
        return Err(limit(format!(
            "compression ratio above {max_ratio}:1 (max_ratio)"
        )));
    }
    Ok(())
}

/// Counts the bytes read from the archive file.
pub(super) struct Counted<R> {
    inner: R,
    count: Rc<Cell<u64>>,
}

impl<R> Counted<R> {
    pub(super) fn new(inner: R) -> (Self, Rc<Cell<u64>>) {
        let count = Rc::new(Cell::new(0));
        let reader = Self {
            inner,
            count: Rc::clone(&count),
        };
        (reader, count)
    }
}

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.count.set(self.count.get() + n as u64);
        Ok(n)
    }
}

/// Watches a decompressed stream, so that cancel and the ratio limit also act while entries are
/// being skipped.
pub(super) struct Watched {
    pub(super) stream: Box<dyn Read>,
    pub(super) shared: Arc<Shared>,
    pub(super) compressed: Rc<Cell<u64>>,
    pub(super) output: u64,
    pub(super) max_ratio: u64,
    /// Set instead of relying on the error surviving the tar reader.
    pub(super) tripped: Rc<Cell<bool>>,
}

impl Read for Watched {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.shared.checkpoint()?;
        let n = self.stream.read(buf)?;
        self.output += n as u64;
        check_ratio(self.output, self.compressed.get(), self.max_ratio)
            .inspect_err(|_| self.tripped.set(true))?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ratio_only_counts_past_the_floor() {
        assert!(check_ratio(RATIO_FLOOR, 1, 2).is_ok());
        assert!(check_ratio(RATIO_FLOOR + 1, RATIO_FLOOR, 2).is_ok());
        let err = check_ratio(RATIO_FLOOR + 1, 1, 2).unwrap_err();
        assert!(is_limit(&err));
        assert!(err.to_string().contains("max_ratio"), "{err}");
        assert!(!is_limit(&io::Error::other("x")));
    }
}
