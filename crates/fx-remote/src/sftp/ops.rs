//! Metadata and tree-changing operations.

use super::error::{is_generic_failure, map_sftp};
use super::listing::{kind_of, mode_of, modified_of};
use fx_core::{EntryKind, FsError, FsResult, RemoveMode, Stat};
use openssh_sftp_client::Sftp;
use openssh_sftp_client::fs::Fs;
use openssh_sftp_client::metadata::Permissions;
use std::path::{Path, PathBuf};
use std::time::Duration;

const KEEP_ALIVE_LIMIT: Duration = Duration::from_secs(20);

pub(super) async fn stat(sftp: &Sftp, path: &Path) -> FsResult<Stat> {
    let metadata = sftp.fs().symlink_metadata(path).await.map_err(map_sftp)?;
    Ok(Stat {
        kind: kind_of(&metadata),
        size: metadata.len(),
        modified: modified_of(&metadata),
        created: None,
        mode: mode_of(&metadata),
    })
}

pub(super) async fn exists(fs: &mut Fs, path: &Path) -> bool {
    fs.symlink_metadata(path).await.is_ok()
}

/// A bare server failure on a call that must not replace anything means the target is taken.
pub(super) async fn refine_taken(sftp: &Sftp, path: &Path, error: FsError) -> FsError {
    if is_generic_failure(&error) && exists(&mut sftp.fs(), path).await {
        return FsError::AlreadyExists;
    }
    error
}

pub(super) async fn mkdir(sftp: &Sftp, path: &Path) -> FsResult<()> {
    match sftp.fs().create_dir(path).await {
        Ok(()) => Ok(()),
        Err(error) => Err(refine_taken(sftp, path, map_sftp(error)).await),
    }
}

/// The client library renames with `posix-rename@openssh.com` when the server offers it, which replaces the target.
/// [`fx_core::FileSystem::rename`] never does, so a taken target is refused first; another writer can still
/// claim the name between the check and the rename.
pub(super) async fn rename(sftp: &Sftp, from: &Path, to: &Path) -> FsResult<()> {
    if exists(&mut sftp.fs(), to).await {
        return Err(FsError::AlreadyExists);
    }
    sftp.fs().rename(from, to).await.map_err(map_sftp)
}

pub(super) async fn set_permissions(sftp: &Sftp, path: &Path, mode: u32) -> FsResult<()> {
    let permissions = Permissions::from((mode & 0o7777) as u16);
    sftp.fs()
        .set_permissions(path, permissions)
        .await
        .map_err(map_sftp)
}

pub(super) async fn keep_alive(sftp: &Sftp) -> FsResult<()> {
    let mut fs = sftp.fs();
    match tokio::time::timeout(KEEP_ALIVE_LIMIT, fs.canonicalize(".")).await {
        Ok(result) => result.map(drop).map_err(map_sftp),
        Err(_) => Err(FsError::Connection("keep-alive timed out".to_owned())),
    }
}

pub(super) async fn remove(sftp: &Sftp, path: &Path, mode: RemoveMode) -> FsResult<()> {
    let mut fs = sftp.fs();
    match mode {
        RemoveMode::File => fs.remove_file(path).await.map_err(map_sftp),
        RemoveMode::EmptyDir => fs.remove_dir(path).await.map_err(map_sftp),
        RemoveMode::Tree => remove_tree(sftp, path).await,
    }
}

/// Symlinks are removed, never followed. Folders are collected parents-first and removed in reverse.
async fn remove_tree(sftp: &Sftp, root: &Path) -> FsResult<()> {
    let mut fs = sftp.fs();
    let mut pending = vec![root.to_path_buf()];
    let mut folders = Vec::new();
    while let Some(folder) = pending.pop() {
        pending.extend(remove_files_in(sftp, &mut fs, &folder).await?);
        folders.push(folder);
    }
    for folder in folders.iter().rev() {
        fs.remove_dir(folder).await.map_err(map_sftp)?;
    }
    Ok(())
}

/// Removes the non-folder children of `folder` and returns its sub-folders.
async fn remove_files_in(sftp: &Sftp, fs: &mut Fs, folder: &Path) -> FsResult<Vec<PathBuf>> {
    let listing = super::listing::list(sftp, folder).await?;
    let mut subfolders = Vec::new();
    for entry in &listing.entries {
        let child = folder.join(listing.name(entry));
        if entry.kind == EntryKind::Dir {
            subfolders.push(child);
            continue;
        }
        fs.remove_file(&child).await.map_err(map_sftp)?;
    }
    Ok(subfolders)
}
