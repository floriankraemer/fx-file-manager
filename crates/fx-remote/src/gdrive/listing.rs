//! Listing and stat.

use super::api::FILES_URL;
use super::model::{Item, parse_rfc3339};
use super::state::Session;
use fx_core::{FsError, FsResult, Listing, RemotePath, Stat};
use serde::Deserialize;
use std::ffi::OsStr;
use std::io;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TargetMeta {
    size: Option<String>,
    created_time: Option<String>,
    modified_time: Option<String>,
}

pub(super) fn build_listing(items: &[Item]) -> FsResult<Listing> {
    let mut listing = Listing::default();
    for item in items {
        listing.push(OsStr::new(&item.name), item.kind.entry_kind(), false, 0)?;
        if let Some(entry) = listing.entries.last_mut() {
            entry.size = item.size;
            entry.modified = item.modified;
            entry.created = item.created;
        }
    }
    Ok(listing)
}

fn stat_of(item: &Item) -> Stat {
    Stat {
        kind: item.kind.entry_kind(),
        size: item.size,
        modified: item.modified,
        created: item.created,
        mode: None,
    }
}

impl Session {
    pub async fn list(&self, path: &RemotePath) -> FsResult<Listing> {
        let dir = self.resolve(path).await?;
        if !dir.kind.is_container() {
            return Err(FsError::Io(io::ErrorKind::NotADirectory.into()));
        }
        build_listing(&self.children(&dir.content_id).await?)
    }

    pub async fn stat(&self, path: &RemotePath) -> FsResult<Stat> {
        let mut item = self.resolve(path).await?;
        if item.is_file_shortcut() {
            self.fill_from_target(&mut item).await?;
        }
        Ok(stat_of(&item))
    }

    async fn fill_from_target(&self, item: &mut Item) -> FsResult<()> {
        let url = format!("{FILES_URL}/{}", item.content_id);
        let fields = [
            ("fields", "size,createdTime,modifiedTime"),
            ("supportsAllDrives", "true"),
        ];
        let meta: TargetMeta = self.api.get(&url, &fields).await?;
        item.size = meta.size.and_then(|size| size.parse().ok());
        item.created = meta.created_time.as_deref().and_then(parse_rfc3339);
        item.modified = meta.modified_time.as_deref().and_then(parse_rfc3339);
        Ok(())
    }
}
