//! Streaming downloads over RETR.

use std::io::{self, Read};

use fx_core::{ByteRange, FsResult};
use suppaftp::{RustlsConnector, TlsConnector, TransferStream};

use super::connect::Session;
use super::error::from_ftp;
use super::gate::Lease;

type Transfer = TransferStream<<RustlsConnector as TlsConnector>::Stream>;

/// Holds the connection for as long as the file is being read.
/// Stopping early aborts the transfer so the connection stays usable.
pub(super) struct FtpReader {
    lease: Lease<Session>,
    transfer: Option<Transfer>,
    remaining: Option<u64>,
}

pub(super) fn open(mut lease: Lease<Session>, path: &str, range: ByteRange) -> FsResult<FtpReader> {
    let result = start(&mut lease, path, range.start);
    let transfer = lease.track(result)?;
    Ok(FtpReader {
        lease,
        transfer: Some(transfer),
        remaining: range.len,
    })
}

/// Resumes with REST where the server has it; otherwise the leading bytes are read and thrown away.
fn start(session: &mut Session, path: &str, offset: u64) -> FsResult<Transfer> {
    let native_offset = session.rest && offset > 0;
    if native_offset {
        let skipped = usize::try_from(offset).unwrap_or(usize::MAX);
        session.ftp.resume_transfer(skipped).map_err(from_ftp)?;
    }
    let mut transfer = session.ftp.retr_as_stream(path).map_err(from_ftp)?;
    if !native_offset {
        discard(&mut transfer, offset)?;
    }
    Ok(transfer)
}

fn discard(transfer: &mut Transfer, count: u64) -> FsResult<()> {
    io::copy(&mut transfer.by_ref().take(count), &mut io::sink())?;
    Ok(())
}

impl FtpReader {
    /// Reads the completion reply so a download the server cut short is an error, not a short file.
    fn complete(&mut self) -> io::Result<()> {
        let Some(transfer) = self.transfer.take() else {
            return Ok(());
        };
        let result = transfer.finish().map_err(from_ftp);
        self.lease.track(result).map_err(io::Error::other)
    }

    fn allowed(&self, wanted: usize) -> usize {
        let Some(remaining) = self.remaining else {
            return wanted;
        };
        wanted.min(usize::try_from(remaining).unwrap_or(usize::MAX))
    }
}

impl Read for FtpReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let limit = self.allowed(buf.len());
        let Some(transfer) = self.transfer.as_mut() else {
            return Ok(0);
        };
        if limit == 0 {
            return Ok(0);
        }
        let read = match transfer.read(&mut buf[..limit]) {
            Ok(read) => read,
            Err(e) => {
                self.lease.discard();
                return Err(e);
            }
        };
        if read == 0 {
            self.complete()?;
        }
        self.remaining = self.remaining.map(|left| left - read as u64);
        Ok(read)
    }
}

impl Drop for FtpReader {
    fn drop(&mut self) {
        let Some(transfer) = self.transfer.take() else {
            return;
        };
        let _ = self.lease.ftp.abort(transfer);
        // Servers answer ABOR with one or two replies and the library reads one, so the control channel
        // may carry a stale reply; the next command on it would read that instead of its own.
        self.lease.discard();
    }
}
