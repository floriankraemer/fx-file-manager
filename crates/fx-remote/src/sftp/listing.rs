//! Directory listings and the metadata mapping shared with `stat`.

use super::error::map_sftp;
use futures_core::Stream;
use fx_core::{EntryKind, FsResult, Listing};
use openssh_sftp_client::Sftp;
use openssh_sftp_client::fs::DirEntry;
use openssh_sftp_client::metadata::MetaData;
use std::future::poll_fn;
use std::path::Path;
use std::time::SystemTime;

pub(super) fn kind_of(metadata: &MetaData) -> EntryKind {
    match metadata.file_type() {
        Some(kind) if kind.is_dir() => EntryKind::Dir,
        Some(kind) if kind.is_symlink() => EntryKind::Symlink,
        Some(kind) if kind.is_file() => EntryKind::File,
        _ => EntryKind::Other,
    }
}

pub(super) fn modified_of(metadata: &MetaData) -> Option<SystemTime> {
    Some(metadata.modified()?.as_system_time())
}

pub(super) fn mode_of(metadata: &MetaData) -> Option<u32> {
    Some(metadata.permissions()?.as_raw().bits() & 0o7777)
}

pub(super) async fn list(sftp: &Sftp, dir: &Path) -> FsResult<Listing> {
    let dir = sftp.fs().open_dir(dir).await.map_err(map_sftp)?;
    let mut stream = Box::pin(dir.read_dir());
    let mut listing = Listing::default();
    while let Some(next) = poll_fn(|cx| stream.as_mut().poll_next(cx)).await {
        push_entry(&mut listing, &next.map_err(map_sftp)?)?;
    }
    listing.shrink_to_fit();
    Ok(listing)
}

fn push_entry(listing: &mut Listing, entry: &DirEntry) -> FsResult<()> {
    let name = entry.filename().as_os_str();
    if name == "." || name == ".." {
        return Ok(());
    }
    let metadata = entry.metadata();
    let hidden = name.as_encoded_bytes().starts_with(b".");
    listing.push(name, kind_of(&metadata), hidden, 0)?;
    if let Some(added) = listing.entries.last_mut() {
        added.size = metadata.len();
        added.modified = modified_of(&metadata);
    }
    Ok(())
}
