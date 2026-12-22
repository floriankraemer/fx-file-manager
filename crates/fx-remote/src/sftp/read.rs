//! Streaming reads: one chunk in memory at a time.

use super::error::map_sftp;
use crate::runtime::RemoteRuntime;
use bytes::BytesMut;
use fx_core::{ByteRange, FsResult};
use openssh_sftp_client::Sftp;
use openssh_sftp_client::file::File;
use std::io::{self, Read, SeekFrom};
use std::path::Path;
use std::pin::Pin;
use tokio::io::AsyncSeek;

/// The server answers with at most its own limit, usually 64 KiB, however much is asked.
const CHUNK_LEN: u32 = 256 * 1024;

pub(super) async fn open(sftp: &Sftp, path: &Path) -> FsResult<File> {
    sftp.open(path).await.map_err(map_sftp)
}

/// Fetches one server-sized chunk per refill. Ceiling: requests are sequential, so throughput is
/// bounded by chunk size over round-trip time; pipelined read-ahead would lift it.
pub(super) struct SftpReader {
    runtime: &'static RemoteRuntime,
    file: File,
    remaining: Option<u64>,
    chunk: BytesMut,
}

impl SftpReader {
    pub fn new(runtime: &'static RemoteRuntime, mut file: File, range: ByteRange) -> Self {
        // Only records the offset locally; the server sees it with the first read.
        let _ = Pin::new(&mut file).start_seek(SeekFrom::Start(range.start));
        Self {
            runtime,
            file,
            remaining: range.len,
            chunk: BytesMut::new(),
        }
    }

    fn refill(&mut self) -> io::Result<()> {
        let wanted = CHUNK_LEN.min(
            self.remaining
                .map_or(u32::MAX, |left| u32::try_from(left).unwrap_or(u32::MAX)),
        );
        let buffer = BytesMut::with_capacity(wanted as usize);
        let read = self.runtime.block_on(self.file.read(wanted, buffer));
        self.chunk = read.map_err(into_io)?.unwrap_or_default();
        Ok(())
    }
}

fn into_io(error: openssh_sftp_client::Error) -> io::Error {
    match map_sftp(error) {
        fx_core::FsError::Io(error) => error,
        other => io::Error::other(other.to_string()),
    }
}

impl Read for SftpReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.remaining == Some(0) {
            return Ok(0);
        }
        if self.chunk.is_empty() {
            self.refill()?;
        }
        let count = out.len().min(self.chunk.len());
        out[..count].copy_from_slice(&self.chunk.split_to(count));
        if let Some(left) = &mut self.remaining {
            *left -= count as u64;
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openssh_sftp_client::Error;

    #[test]
    fn read_failures_keep_the_kind_of_an_io_error() {
        let kept = into_io(Error::IOError(io::ErrorKind::InvalidData.into()));
        assert_eq!(kept.kind(), io::ErrorKind::InvalidData);
        let other = into_io(Error::UnsupportedExtension(&"x"));
        assert_eq!(other.kind(), io::ErrorKind::Other);
        assert!(!other.to_string().is_empty());
    }
}
