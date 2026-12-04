//! Folder creation, deletion and rename-based publishing.

use fx_core::{EntryKind, FsError, FsResult};

use super::connect::Session;
use super::error::from_ftp;
use super::paths::join;

impl Session {
    /// Servers answer 550 both for "exists" and for "cannot", so the entry is looked up to tell them apart.
    pub(super) fn make_dir(&mut self, path: &str) -> FsResult<()> {
        let Err(error) = self.ftp.mkdir(path).map_err(from_ftp) else {
            return Ok(());
        };
        if !error.is_connection_lost() && matches!(self.entry(path), Ok(Some(_))) {
            return Err(FsError::AlreadyExists);
        }
        Err(error)
    }

    pub(super) fn remove_file(&mut self, path: &str) -> FsResult<()> {
        self.ftp.rm(path).map_err(from_ftp)
    }

    pub(super) fn remove_dir(&mut self, path: &str) -> FsResult<()> {
        self.ftp.rmdir(path).map_err(from_ftp)
    }

    /// Deletes files while walking down, then the folders deepest first. Symlinks are deleted, not followed.
    pub(super) fn remove_tree(&mut self, root: &str) -> FsResult<()> {
        let mut folders = vec![root.to_owned()];
        let mut pending = vec![root.to_owned()];
        while let Some(folder) = pending.pop() {
            let subfolders = self.remove_files_in(&folder)?;
            folders.extend(subfolders.iter().cloned());
            pending.extend(subfolders);
        }
        folders
            .iter()
            .rev()
            .try_for_each(|folder| self.remove_dir(folder))
    }

    /// Deletes the non-folder entries of `folder` and returns its subfolders.
    fn remove_files_in(&mut self, folder: &str) -> FsResult<Vec<String>> {
        let mut subfolders = Vec::new();
        for entry in self.list_dir(folder)? {
            let child = join(folder, &entry.name);
            match entry.meta.kind {
                EntryKind::Dir => subfolders.push(child),
                _ => self.remove_file(&child)?,
            }
        }
        Ok(subfolders)
    }

    /// Publishes `from` as `to` only while `to` is still absent. Plain RNTO overwrites on many servers,
    /// so the check narrows the race but cannot close it.
    pub(super) fn rename_unless_present(&mut self, from: &str, to: &str) -> FsResult<()> {
        if self.entry(to)?.is_some() {
            return Err(FsError::AlreadyExists);
        }
        self.ftp.rename(from, to).map_err(from_ftp)
    }
}
