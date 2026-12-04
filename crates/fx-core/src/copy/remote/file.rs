//! Copying one file's bytes.

use super::Ctx;
use super::endpoint::{Endpoint, io_error};
use super::place::Placed;
use super::route::{Route, route};
use crate::copy::Meta;
use crate::copy::plan::Op;
use crate::copy::progress::{ErrorOp, Progress};
use crate::fs::RemoveMode;
use crate::{ByteRange, FsError};
use std::io::{self, Read, Write};
use std::sync::atomic::Ordering;

pub(super) struct FileJob {
    pub(super) item: usize,
    pub(super) src: Endpoint,
    pub(super) dst: Endpoint,
    pub(super) meta: Meta,
    /// The listing gave a size, so it is already in the byte total.
    pub(super) sized: bool,
}

enum Done {
    Copied,
    Skipped,
}

impl Ctx<'_> {
    pub(super) fn copy_file(&self, job: &FileJob) {
        let result = self.sh.checkpoint().and_then(|()| self.transfer(job));
        match result {
            Ok(Done::Copied) => Progress::add(&self.sh.progress.files_done, 1),
            Ok(Done::Skipped) => self.skip(job.item),
            Err(e) => self.fail(job.item, &job.src.shown(), ErrorOp::Copy, &e),
        }
    }

    fn transfer(&self, job: &FileJob) -> io::Result<Done> {
        self.sh
            .progress
            .set_current(&job.src.shown(), job.meta.size);
        if self.copied_by_server(job) {
            Progress::add(&self.sh.progress.bytes_done, job.meta.size);
            return Ok(Done::Copied);
        }
        let Some(placed) = self.place_file(job)? else {
            return Ok(Done::Skipped);
        };
        self.stream(job, placed)?;
        Ok(Done::Copied)
    }

    /// Dropping the writer on an error discards the partial file.
    fn stream(&self, job: &FileJob, placed: Placed) -> io::Result<()> {
        let Placed {
            mut writer,
            at,
            replaces,
        } = placed;
        self.pump(job, writer.as_mut())?;
        writer.commit().map_err(io_error)?;
        let Some(target) = replaces else {
            return Ok(());
        };
        let fs = at.fs();
        fs.remove(target.path(), RemoveMode::File)
            .map_err(io_error)?;
        fs.rename(at.path(), target.path()).map_err(io_error)
    }

    fn pump(&self, job: &FileJob, writer: &mut dyn Write) -> io::Result<()> {
        let range = ByteRange::FULL;
        let mut reader = job
            .src
            .fs()
            .open_read(job.src.path(), range)
            .map_err(io_error)?;
        let mut buf = vec![0; self.buf_size];
        loop {
            self.sh.checkpoint()?;
            let n = match reader.read(&mut buf) {
                Ok(0) => return Ok(()),
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            writer.write_all(&buf[..n])?;
            self.count(job, n as u64);
        }
    }

    fn count(&self, job: &FileJob, bytes: u64) {
        Progress::add(&self.sh.progress.bytes_done, bytes);
        if !job.sized {
            Progress::add(&self.sh.progress.bytes_total, bytes);
        }
    }

    /// Same-server copies stay on the server when it can do that and the name is free. The free-name check
    /// is not atomic; a clash is still caught by the exclusive create of the streamed fallback.
    fn copied_by_server(&self, job: &FileJob) -> bool {
        let (src, dst) = (&job.src, &job.dst);
        let by_server = route(Op::Copy, src.on_same_server(dst), src.fs().caps());
        if by_server != Route::ServerSide || self.server_copy_off.load(Ordering::Relaxed) {
            return false;
        }
        if !matches!(dst.fs().stat(dst.path()), Err(FsError::NotFound)) {
            return false;
        }
        match src.fs().server_copy(src.path(), dst.path()) {
            Ok(()) => true,
            Err(FsError::Unsupported) => {
                self.server_copy_off.store(true, Ordering::Relaxed);
                false
            }
            Err(e) => {
                log::debug!(
                    "server-side copy of {} failed, streaming: {e}",
                    src.shown().display()
                );
                false
            }
        }
    }
}
