//! Extraction limits and the counting that enforces them.

use crate::copy::Shared;
use std::cell::Cell;
use std::io::{self, Read};
use std::rc::Rc;
use std::sync::Arc;
use std::{error, fmt};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Total uncompressed bytes; free space at the destination (less a margin) caps it further.
    pub max_total_bytes: u64,
    pub max_entries: u64,
    /// Uncompressed to compressed size, checked once the output passes `ratio_floor`.
    pub max_ratio: u64,
    /// Below this much output a high ratio is harmless: files full of zeros compress that well.
    pub ratio_floor: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_total_bytes: 64 << 30,
            max_entries: 1_000_000,
            max_ratio: 1000,
            ratio_floor: 1 << 30,
        }
    }
}

/// The error that ends a listing, or aborts an extraction and removes its output.
#[derive(Debug)]
struct LimitExceeded(String);

impl fmt::Display for LimitExceeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "archive limit exceeded: {}", self.0)
    }
}

impl error::Error for LimitExceeded {}

pub(super) fn limit(what: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, LimitExceeded(what))
}

pub(super) fn is_limit(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<LimitExceeded>())
}

/// The limit a watched stream ran into.
#[derive(Clone, Copy)]
pub(super) enum Trip {
    Ratio,
    Output,
}

impl Trip {
    pub(super) fn error(self, limits: &Limits) -> io::Error {
        limit(match self {
            Self::Ratio => format!("compression ratio above {}:1 (max_ratio)", limits.max_ratio),
            Self::Output => format!(
                "more than {} bytes of content (max_total_gib)",
                limits.max_total_bytes
            ),
        })
    }
}

fn exceeds_ratio(output: u64, compressed: u64, limits: &Limits) -> bool {
    output > limits.ratio_floor && output > compressed.saturating_mul(limits.max_ratio)
}

pub(super) fn check_ratio(output: u64, compressed: u64, limits: &Limits) -> io::Result<()> {
    if exceeds_ratio(output, compressed, limits) {
        return Err(Trip::Ratio.error(limits));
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

/// Watches a decompressed stream, so that cancel and the limits also act while entries are being
/// skipped.
pub(super) struct Watched {
    pub(super) stream: Box<dyn Read>,
    pub(super) shared: Arc<Shared>,
    pub(super) compressed: Rc<Cell<u64>>,
    pub(super) output: u64,
    pub(super) limits: Limits,
    pub(super) max_output: u64,
    /// Set instead of relying on the error surviving the tar reader.
    pub(super) tripped: Rc<Cell<Option<Trip>>>,
}

impl Watched {
    fn trip(&self) -> Option<Trip> {
        if self.output > self.max_output {
            return Some(Trip::Output);
        }
        exceeds_ratio(self.output, self.compressed.get(), &self.limits).then_some(Trip::Ratio)
    }
}

impl Read for Watched {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.shared.checkpoint()?;
        let n = self.stream.read(buf)?;
        self.output += n as u64;
        if let Some(trip) = self.trip() {
            self.tripped.set(Some(trip));
            return Err(trip.error(&self.limits));
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ratio_only_counts_past_the_floor() {
        let limits = Limits {
            max_ratio: 2,
            ratio_floor: 100,
            ..Limits::default()
        };
        assert!(check_ratio(100, 1, &limits).is_ok());
        assert!(check_ratio(101, 100, &limits).is_ok());
        let err = check_ratio(101, 1, &limits).unwrap_err();
        assert!(is_limit(&err));
        assert!(err.to_string().contains("max_ratio"), "{err}");
        assert!(!is_limit(&io::Error::other("x")));
    }
}
