//! Uploads. HTTP PUT needs the length up front, so the data is spooled to an unnamed temporary file first.

use super::http::{Session, ensure_success};
use fx_core::{FsError, FsResult, FsWriter, RemotePath};
use std::fs::File;
use std::io::{self, BufWriter, Seek, Write};
use std::sync::Arc;

/// Dropping it without [`FsWriter::commit`] drops the spool file and nothing reaches the server.
struct SpoolWriter {
    session: Arc<Session>,
    url: String,
    spool: BufWriter<File>,
}

impl Write for SpoolWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.spool.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.spool.flush()
    }
}

impl FsWriter for SpoolWriter {
    fn commit(self: Box<Self>) -> FsResult<()> {
        let Self {
            session,
            url,
            spool,
        } = *self;
        let mut file = spool
            .into_inner()
            .map_err(|e| FsError::Io(e.into_error()))?;
        let len = file.metadata()?.len();
        file.rewind()?;
        session.block(async {
            let response = session.put_new(&url, file, len).await?;
            ensure_success(response).map(drop)
        })
    }
}

/// The existence check gives a clean error early, and covers servers that ignore `If-None-Match`.
/// Those servers keep a window between the check and the PUT in which a concurrent creator can be overwritten.
pub(super) fn create_new(session: &Arc<Session>, path: &RemotePath) -> FsResult<Box<dyn FsWriter>> {
    if exists(session, path)? {
        return Err(FsError::AlreadyExists);
    }
    Ok(Box::new(SpoolWriter {
        session: session.clone(),
        url: session.endpoint.url(path, false),
        spool: BufWriter::new(tempfile::tempfile()?),
    }))
}

fn exists(session: &Session, path: &RemotePath) -> FsResult<bool> {
    match super::listing::stat(session, path) {
        Ok(_) => Ok(true),
        Err(FsError::NotFound) => Ok(false),
        Err(e) => Err(e),
    }
}
