//! Folder listings and metadata through PROPFIND.

use super::endpoint::Endpoint;
use super::http::{Call, Session, ensure_success};
use super::xml::{PROPFIND_BODY, Resource, parse_multistatus};
use fx_core::{EntryKind, FsError, FsResult, Listing, RemotePath, Stat};
use std::ffi::OsStr;
use std::io;

pub(super) fn list(session: &Session, path: &RemotePath) -> FsResult<Listing> {
    let resources = session.block(propfind(session, path, "1", true))?;
    build_listing(&session.endpoint, path, resources)
}

pub(super) fn stat(session: &Session, path: &RemotePath) -> FsResult<Stat> {
    let resources = session.block(propfind(session, path, "0", false))?;
    let own = own_resource(&session.endpoint, path, resources)
        .ok_or_else(|| FsError::Protocol("the server did not describe the resource".to_owned()))?;
    Ok(stat_of(&own))
}

pub(super) fn keep_alive(session: &Session) -> FsResult<()> {
    stat(session, &RemotePath::root()).map(drop)
}

async fn propfind(
    session: &Session,
    path: &RemotePath,
    depth: &'static str,
    collection: bool,
) -> FsResult<Vec<Resource>> {
    let url = session.endpoint.url(path, collection);
    let call = Call::new("PROPFIND", url)
        .header("Depth", depth)
        .header("Content-Type", "application/xml")
        .body(PROPFIND_BODY);
    let response = ensure_success(session.send(&call).await?)?;
    let text = response
        .text()
        .await
        .map_err(super::http::transport_error)?;
    parse_multistatus(&text).map_err(FsError::Protocol)
}

fn own_resource(
    endpoint: &Endpoint,
    path: &RemotePath,
    resources: Vec<Resource>,
) -> Option<Resource> {
    resources
        .into_iter()
        .find(|r| endpoint.path_of(&r.href).as_ref() == Some(path))
}

fn stat_of(resource: &Resource) -> Stat {
    Stat {
        kind: kind_of(resource),
        size: resource.size.filter(|_| !resource.is_dir),
        modified: resource.modified,
        created: None,
        mode: None,
    }
}

fn kind_of(resource: &Resource) -> EntryKind {
    if resource.is_dir {
        EntryKind::Dir
    } else {
        EntryKind::File
    }
}

fn build_listing(
    endpoint: &Endpoint,
    folder: &RemotePath,
    resources: Vec<Resource>,
) -> FsResult<Listing> {
    let mut listing = Listing::default();
    for resource in &resources {
        let Some(path) = endpoint.path_of(&resource.href) else {
            continue;
        };
        if path == *folder && !resource.is_dir {
            return Err(FsError::Io(io::Error::from(io::ErrorKind::NotADirectory)));
        }
        if path.parent().as_ref() == Some(folder) {
            push_entry(&mut listing, &path, resource)?;
        }
    }
    Ok(listing)
}

fn push_entry(listing: &mut Listing, path: &RemotePath, resource: &Resource) -> FsResult<()> {
    let name = path.file_name().unwrap_or_default();
    listing.push(
        OsStr::new(name),
        kind_of(resource),
        name.starts_with('.'),
        0,
    )?;
    let stat = stat_of(resource);
    if let Some(entry) = listing.entries.last_mut() {
        entry.size = stat.size;
        entry.modified = stat.modified;
    }
    Ok(())
}
