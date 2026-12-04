//! Streaming writes. SFTP needs no known length, so nothing is spooled.

use super::blocking::block_on;
use super::error::map_sftp;
use super::ops::refine_taken;
use crate::runtime::RemoteRuntime;
use fx_core::{FsResult, FsWriter};
use openssh_sftp_client::Sftp;
use openssh_sftp_client::file::TokioCompatFile;
use std::io::{self, Write};
use std::path::PathBuf;
use std::pin::Pin;
use tokio::io::{AsyncWriteExt, ErrorKind};

/// Opens with create-and-exclusive, so an existing file or dangling symlink at `path` is never touched.
pub(super) async fn create_new(
    runtime: &'static RemoteRuntime,
    sftp: &Sftp,
    path: PathBuf,
) -> FsResult<SftpWriter> {
    let opened = sftp
        .options()
        .write(true)
        .create_new(true)
        .open(&path)
        .await;
    let file = match opened {
        Ok(file) => file,
        Err(error) => return Err(refine_taken(sftp, &path, map_sftp(error)).await),
    };
    Ok(SftpWriter {
        runtime,
        sftp: sftp.fs(),
        file: Box::pin(TokioCompatFile::new(file)),
        path,
        committed: false,
    })
}

/// Deletes the half-written file unless committed, so a failed transfer leaves nothing behind.
pub(super) struct SftpWriter {
    runtime: &'static RemoteRuntime,
    sftp: openssh_sftp_client::fs::Fs,
    file: Pin<Box<TokioCompatFile>>,
    path: PathBuf,
    committed: bool,
}

fn broken(error: io::Error) -> io::Error {
    match error.kind() {
        ErrorKind::Other => io::Error::other(error.to_string()),
        _ => error,
    }
}

impl Write for SftpWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        block_on(self.runtime, self.file.write(buf)).map_err(broken)
    }

    fn flush(&mut self) -> io::Result<()> {
        block_on(self.runtime, self.file.flush()).map_err(broken)
    }
}

impl FsWriter for SftpWriter {
    fn commit(mut self: Box<Self>) -> FsResult<()> {
        block_on(self.runtime, self.file.shutdown()).map_err(broken)?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for SftpWriter {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        let _ = block_on(self.runtime, self.sftp.remove_file(&self.path));
    }
}
