//! Path to item resolution over Drive's id-based tree, with the virtual top-level folders.

use super::api::{DRIVES_URL, FILES_URL};
use super::model::{
    DriveList, FILE_FIELDS, FileList, Item, MY_DRIVE, MY_DRIVE_ID, ROOT_ID, SHARED_DRIVES,
    SHARED_DRIVES_ID, SHARED_WITH_ME, SHARED_WITH_ME_ID, assign_display_names,
};
use super::state::Session;
use fx_core::{FsError, FsResult, RemotePath};
use serde::Deserialize;
use std::io;

const PAGE_SIZE: &str = "1000";

pub(super) fn root_item() -> Item {
    Item::virtual_dir(ROOT_ID, ROOT_ID, "")
}

fn top_level() -> Vec<Item> {
    vec![
        Item::virtual_dir(MY_DRIVE_ID, MY_DRIVE_ID, MY_DRIVE),
        Item::virtual_dir(SHARED_DRIVES_ID, SHARED_DRIVES_ID, SHARED_DRIVES),
        Item::virtual_dir(SHARED_WITH_ME_ID, SHARED_WITH_ME_ID, SHARED_WITH_ME),
    ]
}

fn is_virtual(id: &str) -> bool {
    id.starts_with('@')
}

/// New files and folders go into real folders only; the virtual ones and Drive's own roots are not writable.
pub(super) fn writable_parent(parent: &Item) -> FsResult<()> {
    if !parent.kind.is_container() {
        return Err(FsError::Io(io::ErrorKind::NotADirectory.into()));
    }
    if is_virtual(&parent.content_id) {
        return Err(FsError::PermissionDenied);
    }
    Ok(())
}

/// Entries that cannot be renamed, moved or removed from here.
pub(super) fn ensure_mutable(item: &Item) -> FsResult<()> {
    if item.fixed {
        return Err(FsError::PermissionDenied);
    }
    Ok(())
}

#[derive(Deserialize)]
struct IdOnly {
    id: String,
}

impl Session {
    pub async fn resolve(&self, path: &RemotePath) -> FsResult<Item> {
        let mut current = root_item();
        for name in path.components() {
            current = self.child(&current, name).await?;
        }
        Ok(current)
    }

    /// The folder that holds `path` and the name `path` has in it.
    pub async fn resolve_parent(&self, path: &RemotePath) -> FsResult<(Item, String)> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(FsError::PermissionDenied);
        };
        Ok((self.resolve(&parent).await?, name.to_owned()))
    }

    async fn child(&self, parent: &Item, name: &str) -> FsResult<Item> {
        if !parent.kind.is_container() {
            return Err(FsError::NotFound);
        }
        if let Some(cached) = self.cached_children(&parent.content_id)
            && let Some(found) = cached.into_iter().find(|item| item.name == name)
        {
            return Ok(found);
        }
        let fresh = self.children(&parent.content_id).await?;
        fresh
            .into_iter()
            .find(|item| item.name == name)
            .ok_or(FsError::NotFound)
    }

    /// The contents of a folder as Drive has them now.
    pub async fn children(&self, id: &str) -> FsResult<Vec<Item>> {
        let items = match id {
            ROOT_ID => return Ok(top_level()),
            SHARED_DRIVES_ID => self.fetch_shared_drives().await?,
            SHARED_WITH_ME_ID => {
                self.fetch_files("sharedWithMe = true and trashed = false", id)
                    .await?
            }
            _ => {
                let query = format!("'{}' in parents and trashed = false", id.replace('\'', ""));
                self.fetch_files(&query, id).await?
            }
        };
        self.store_children(id, &items);
        Ok(items)
    }

    pub async fn ensure_free(&self, parent: &Item, name: &str) -> FsResult<()> {
        self.ensure_name_free(&parent.content_id, name).await
    }

    /// Drive allows duplicate names, so asking right before creating is the only guard against overwriting.
    pub async fn ensure_name_free(&self, parent_id: &str, name: &str) -> FsResult<()> {
        let siblings = self.children(parent_id).await?;
        if siblings.iter().any(|item| item.name == name) {
            return Err(FsError::AlreadyExists);
        }
        Ok(())
    }

    /// Drive's own id for a folder: the `root` alias is replaced by the real id of My Drive.
    pub async fn real_id(&self, id: &str) -> FsResult<String> {
        if id != MY_DRIVE_ID {
            return Ok(id.to_owned());
        }
        let resolved = self.my_drive_id.get_or_try_init(|| async {
            let url = format!("{FILES_URL}/{MY_DRIVE_ID}");
            let root: IdOnly = self.api.get(&url, &[("fields", "id")]).await?;
            Ok::<_, FsError>(root.id)
        });
        Ok(resolved.await?.clone())
    }

    async fn fetch_files(&self, query: &str, listed_in: &str) -> FsResult<Vec<Item>> {
        let fields = format!("nextPageToken,files({FILE_FIELDS})");
        let mut items = Vec::new();
        let mut page_token = String::new();
        loop {
            let mut params = vec![
                ("q", query),
                ("fields", fields.as_str()),
                ("pageSize", PAGE_SIZE),
                ("supportsAllDrives", "true"),
                ("includeItemsFromAllDrives", "true"),
                ("corpora", "allDrives"),
            ];
            if !page_token.is_empty() {
                params.push(("pageToken", page_token.as_str()));
            }
            let page: FileList = self.api.get(FILES_URL, &params).await?;
            items.extend(
                page.files
                    .into_iter()
                    .map(|f| Item::from_file(f, listed_in)),
            );
            let Some(next) = page.next_page_token else {
                break;
            };
            page_token = next;
        }
        assign_display_names(&mut items);
        Ok(items)
    }

    async fn fetch_shared_drives(&self) -> FsResult<Vec<Item>> {
        let mut items = Vec::new();
        let mut page_token = String::new();
        loop {
            let mut params = vec![
                ("fields", "nextPageToken,drives(id,name,createdTime)"),
                ("pageSize", "100"),
            ];
            if !page_token.is_empty() {
                params.push(("pageToken", page_token.as_str()));
            }
            let page: DriveList = self.api.get(DRIVES_URL, &params).await?;
            items.extend(page.drives.into_iter().map(Item::from_shared_drive));
            let Some(next) = page.next_page_token else {
                break;
            };
            page_token = next;
        }
        assign_display_names(&mut items);
        Ok(items)
    }
}
