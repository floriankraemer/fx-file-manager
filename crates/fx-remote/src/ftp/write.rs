//! Uploads: stream into a hidden temporary name, publish with RNFR/RNTO on commit.
//!
//! STOR cannot create exclusively, so the target is checked first and again right before the rename.
//! Dropping the writer without committing deletes the temporary file.

use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use fx_core::{FsError, FsResult, FsWriter};
use suppaftp::{RustlsConnector, TlsConnector, TransferStream};

use super::connect::{Dialer, Session};
use super::error::from_ftp;
use super::gate::Lease;
use super::paths::{split, temp_name};

type Transfer = TransferStream<<RustlsConnector as TlsConnector>::Stream>;

pub(super) struct FtpWriter {
    lease: Lease<Session>,
    transfer: Option<Transfer>,
    target: String,
    temp: String,
    published: bool,
    dialer: Arc<Dialer>,
    /// Set when the server rejects RNFR/RNTO: without rename nothing can be published.
    no_rename: Arc<AtomicBool>,
}

fn unique_nonce() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64);
    nanos ^ COUNTER.fetch_add(1, Ordering::Relaxed).rotate_left(48)
}

pub(super) fn create(
    mut lease: Lease<Session>,
    target: String,
    no_rename: Arc<AtomicBool>,
    dialer: Arc<Dialer>,
) -> FsResult<Box<dyn FsWriter>> {
    let (parent, name) = split(&target);
    let temp = format!("{parent}/{}", temp_name(name, unique_nonce())).replace("//", "/");
    let result = begin(&mut lease, &target, &temp);
    let transfer = lease.track(result)?;
    Ok(Box::new(FtpWriter {
        lease,
        transfer: Some(transfer),
        target,
        temp,
        published: false,
        dialer,
        no_rename,
    }))
}

fn begin(session: &mut Session, target: &str, temp: &str) -> FsResult<Transfer> {
    if session.entry(target)?.is_some() {
        return Err(FsError::AlreadyExists);
    }
    session.ftp.put_with_stream(temp).map_err(from_ftp)
}

impl FtpWriter {
    fn publish(&mut self) -> FsResult<()> {
        let result = self.lease.rename_unless_present(&self.temp, &self.target);
        let result = self.lease.track(result);
        if matches!(result, Err(FsError::Unsupported)) {
            self.no_rename.store(true, Ordering::Relaxed);
        }
        result?;
        self.published = true;
        Ok(())
    }

    fn finish_upload(&mut self) -> FsResult<()> {
        let Some(transfer) = self.transfer.take() else {
            return Ok(());
        };
        let result = transfer.finish().map_err(from_ftp);
        self.lease.track(result)
    }
}

impl FtpWriter {
    /// An unfinished STOR leaves the control channel waiting for its reply; ABOR settles it.
    fn abort_upload(&mut self) {
        let Some(transfer) = self.transfer.take() else {
            return;
        };
        let _ = self.lease.ftp.abort(transfer);
        // See `FtpReader::drop`: the control channel may still carry the second reply to ABOR.
        self.lease.discard();
    }

    /// A control channel that is out of step would answer DELE with a stale reply, so cleanup
    /// then runs on a session of its own.
    fn remove_temp(&mut self) -> FsResult<()> {
        if self.lease.is_healthy() {
            let removal = self.lease.remove_file(&self.temp);
            return self.lease.track(removal);
        }
        self.dialer.open()?.remove_file(&self.temp)
    }
}

impl Write for FtpWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let Some(transfer) = self.transfer.as_mut() else {
            return Err(io::Error::other("the upload already ended"));
        };
        transfer.write(buf).inspect_err(|_| self.lease.discard())
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.transfer.as_mut() {
            Some(transfer) => transfer.flush(),
            None => Ok(()),
        }
    }
}

impl FsWriter for FtpWriter {
    fn commit(mut self: Box<Self>) -> FsResult<()> {
        self.finish_upload()?;
        self.publish()
    }
}

impl Drop for FtpWriter {
    fn drop(&mut self) {
        if self.published {
            return;
        }
        self.abort_upload();
        if let Err(e) = self.remove_temp() {
            log::debug!("ftp: temporary upload {} not removed: {e}", self.temp);
        }
    }
}
