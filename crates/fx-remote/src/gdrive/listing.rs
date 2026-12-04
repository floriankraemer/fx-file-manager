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

#[cfg(test)]
mod tests {
    use super::super::model::Item;
    use super::*;
    use fx_core::EntryKind;

    fn item(json: &str) -> Item {
        Item::from_file(serde_json::from_str(json).unwrap(), "p")
    }

    #[test]
    fn listing_carries_kind_size_and_times() {
        let items = [
            item(
                r#"{"id":"1","name":"a.txt","mimeType":"text/plain","size":"7","createdTime":"2024-01-01T00:00:00Z","modifiedTime":"2024-01-02T00:00:00Z"}"#,
            ),
            item(r#"{"id":"2","name":"d","mimeType":"application/vnd.google-apps.folder"}"#),
        ];
        let listing = build_listing(&items).unwrap();
        assert_eq!(listing.len(), 2);
        let file = &listing.entries[0];
        assert_eq!(
            (listing.name(file).to_str(), file.kind, file.size),
            (Some("a.txt"), EntryKind::File, Some(7))
        );
        assert!(file.created.is_some() && file.modified.is_some());
        assert_eq!(listing.entries[1].kind, EntryKind::Dir);
        assert!(!file.hidden);
    }

    #[test]
    fn stat_mirrors_the_item() {
        let it = item(r#"{"id":"1","name":"a","mimeType":"text/plain","size":"3"}"#);
        let stat = stat_of(&it);
        assert_eq!(
            (stat.kind, stat.size, stat.mode),
            (EntryKind::File, Some(3), None)
        );
    }
}
