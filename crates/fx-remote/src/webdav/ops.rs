//! Folder creation, move, copy and delete.

use super::http::{Call, Session, ensure_success};
use super::listing;
use fx_core::{EntryKind, FsError, FsResult, RemotePath, RemoveMode};
use std::io;

pub(super) fn mkdir(session: &Session, path: &RemotePath) -> FsResult<()> {
    // Some servers (rclone) answer MKCOL on an existing collection with success instead of 405.
    if listing::stat(session, path).is_ok() {
        return Err(FsError::AlreadyExists);
    }
    let call = Call::new("MKCOL", session.endpoint.url(path, true));
    session.block(async {
        let response = session.send(&call).await?;
        if response.status().as_u16() == 405 {
            return Err(FsError::AlreadyExists);
        }
        ensure_success(response).map(drop)
    })
}

/// MOVE or COPY with `Overwrite: F`, which the server answers with 412 when the target exists.
pub(super) fn transfer(
    session: &Session,
    method: &str,
    from: &RemotePath,
    to: &RemotePath,
) -> FsResult<()> {
    let call = Call::new(method, session.endpoint.url(from, false))
        .header("Destination", session.endpoint.url(to, false))
        .header("Overwrite", "F");
    session.block(async { ensure_success(session.send(&call).await?).map(drop) })
}

pub(super) fn remove(session: &Session, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
    guard_kind(session, path, mode)?;
    let call = Call::new(
        "DELETE",
        session.endpoint.url(path, mode != RemoveMode::File),
    );
    session.block(async {
        let response = ensure_success(session.send(&call).await?)?;
        if response.status().as_u16() == 207 {
            return Err(FsError::Protocol(
                "the server could not delete everything".to_owned(),
            ));
        }
        Ok(())
    })
}

/// DELETE removes files and whole trees alike, so the requested mode is checked against what is there first.
fn guard_kind(session: &Session, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
    if mode == RemoveMode::Tree {
        return Ok(());
    }
    let is_dir = listing::stat(session, path)?.kind == EntryKind::Dir;
    if mode == RemoveMode::File {
        return refuse_if(is_dir, io::ErrorKind::IsADirectory);
    }
    refuse_if(!is_dir, io::ErrorKind::NotADirectory)?;
    refuse_if(
        !listing::list(session, path)?.is_empty(),
        io::ErrorKind::DirectoryNotEmpty,
    )
}

fn refuse_if(condition: bool, kind: io::ErrorKind) -> FsResult<()> {
    if condition {
        return Err(FsError::Io(io::Error::from(kind)));
    }
    Ok(())
}
