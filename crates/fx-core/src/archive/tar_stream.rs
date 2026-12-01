//! Reading tar with bounded memory: the `tar` crate buffers long names and PAX records whole, so
//! each step to the next entry may only consume that entry's data plus a header allowance.

use super::format::Format;
use super::meter::{Limits, Trip, Watched};
use super::source;
use crate::copy::Shared;
use std::cell::Cell;
use std::io::{self, Read, Seek, SeekFrom};
use std::rc::Rc;
use std::sync::Arc;

/// Room for the headers between two entries, long names and PAX records included.
const HEADER_ALLOWANCE: u64 = 1 << 20;

/// The bytes the tar reader may still consume before it reaches the next entry.
#[derive(Clone)]
pub(super) struct Allowance(Rc<Cell<u64>>);

impl Allowance {
    /// Call for every entry the tar reader hands out, before reading its content.
    pub(super) fn entry<R: Read>(&self, entry: &tar::Entry<'_, R>) {
        let padded = stored_size(entry).saturating_add(512);
        self.0.set(padded.saturating_add(HEADER_ALLOWANCE));
    }

    fn consume(&self, n: u64) {
        self.0.set(self.0.get().saturating_sub(n));
    }
}

pub(super) struct Capped<R> {
    inner: R,
    left: Allowance,
}

impl<R> Capped<R> {
    pub(super) fn new(inner: R) -> (Self, Allowance) {
        let left = Allowance(Rc::new(Cell::new(HEADER_ALLOWANCE)));
        let reader = Self {
            inner,
            left: left.clone(),
        };
        (reader, left)
    }
}

impl<R: Read> Read for Capped<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.left.0.get();
        if left == 0 && !buf.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "tar header data is too large",
            ));
        }
        let max = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));
        let n = self.inner.read(&mut buf[..max])?;
        self.left.consume(n as u64);
        Ok(n)
    }
}

impl<R: Seek> Seek for Capped<R> {
    /// Skipping an entry by seeking uses up its share like reading it would.
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        if let SeekFrom::Current(n) = pos {
            self.left.consume(n.unsigned_abs());
        }
        self.inner.seek(pos)
    }
}

/// The bytes of `entry` in the archive; for a sparse file `size()` is the expanded size.
pub(super) fn stored_size<R: Read>(entry: &tar::Entry<'_, R>) -> u64 {
    let header = entry.header();
    if header.entry_type().is_gnu_sparse() {
        return header.entry_size().unwrap_or(0);
    }
    entry.size()
}

/// `git archive` writes a global PAX header, which describes the archive rather than a file.
pub(super) fn is_metadata<R: Read>(entry: &tar::Entry<'_, R>) -> bool {
    entry.header().entry_type().is_pax_global_extensions()
}

pub(super) struct Stream {
    pub(super) tar: tar::Archive<Capped<Watched>>,
    pub(super) allowance: Allowance,
    /// Which limit ended the stream, as the tar reader may not keep the error.
    pub(super) tripped: Rc<Cell<Option<Trip>>>,
}

/// The tar stream of `file`, watched for cancel, the compression ratio and `max_output`.
pub(super) fn open(
    format: Format,
    file: impl Read + 'static,
    shared: &Arc<Shared>,
    limits: Limits,
    max_output: u64,
) -> io::Result<Stream> {
    let (file, compressed) = super::meter::Counted::new(file);
    let tripped = Rc::new(Cell::new(None));
    let watched = Watched {
        stream: source::decoder(format, file)?,
        shared: Arc::clone(shared),
        compressed,
        output: 0,
        limits,
        max_output,
        tripped: Rc::clone(&tripped),
    };
    let (capped, allowance) = Capped::new(watched);
    Ok(Stream {
        tar: tar::Archive::new(capped),
        allowance,
        tripped,
    })
}
