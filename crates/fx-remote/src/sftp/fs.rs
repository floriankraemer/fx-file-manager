//! [`FileSystem`] over one SFTP session.

use super::blocking::block_on;
use super::{listing, ops, read, write};
use crate::runtime::RemoteRuntime;
use fx_core::{
    ByteRange, Caps, FileSystem, FsResult, FsWriter, Listing, RemotePath, RemoveMode, Stat,
};
use openssh_sftp_client::Sftp;
use std::io::Read;
use std::path::PathBuf;

const CAPS: Caps = Caps {
    writable: true,
    rename: true,
    set_permissions: true,
    server_copy: false,
    server_move: true,
    ranged_read: true,
    trash: false,
    open_with: false,
};

pub(super) struct SftpFs {
    runtime: &'static RemoteRuntime,
    sftp: Sftp,
    home: PathBuf,
}

impl SftpFs {
    pub fn new(runtime: &'static RemoteRuntime, sftp: Sftp, home: PathBuf) -> Self {
        Self {
            runtime,
            sftp,
            home,
        }
    }

    /// A leading `~` component is the login directory, which is how a starting folder of `~` or `~/src` is stored.
    fn server_path(&self, path: &RemotePath) -> PathBuf {
        let mut components = path.components().peekable();
        let mut resolved = match components.next_if_eq(&"~") {
            Some(_) => self.home.clone(),
            None => PathBuf::from("/"),
        };
        resolved.extend(components);
        resolved
    }
}

impl FileSystem for SftpFs {
    fn caps(&self) -> Caps {
        CAPS
    }

    fn list(&self, path: &RemotePath) -> FsResult<Listing> {
        block_on(
            self.runtime,
            listing::list(&self.sftp, &self.server_path(path)),
        )
    }

    fn stat(&self, path: &RemotePath) -> FsResult<Stat> {
        block_on(self.runtime, ops::stat(&self.sftp, &self.server_path(path)))
    }

    fn open_read(&self, path: &RemotePath, range: ByteRange) -> FsResult<Box<dyn Read + Send>> {
        let file = block_on(
            self.runtime,
            read::open(&self.sftp, &self.server_path(path)),
        )?;
        Ok(Box::new(read::SftpReader::new(self.runtime, file, range)))
    }

    fn create_new(&self, path: &RemotePath, _len_hint: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
        let path = self.server_path(path);
        let writer = block_on(
            self.runtime,
            write::create_new(self.runtime, &self.sftp, path),
        )?;
        Ok(Box::new(writer))
    }

    fn mkdir(&self, path: &RemotePath) -> FsResult<()> {
        block_on(
            self.runtime,
            ops::mkdir(&self.sftp, &self.server_path(path)),
        )
    }

    fn rename(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        let (from, to) = (self.server_path(from), self.server_path(to));
        block_on(self.runtime, ops::rename(&self.sftp, &from, &to))
    }

    fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
        block_on(
            self.runtime,
            ops::remove(&self.sftp, &self.server_path(path), mode),
        )
    }

    fn keep_alive(&self) -> FsResult<()> {
        block_on(self.runtime, ops::keep_alive(&self.sftp))
    }

    fn server_move(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        self.rename(from, to)
    }

    fn set_permissions(&self, path: &RemotePath, mode: u32) -> FsResult<()> {
        let path = self.server_path(path);
        block_on(self.runtime, ops::set_permissions(&self.sftp, &path, mode))
    }
}
