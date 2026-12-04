//! Listing folders and looking up single paths.

use super::keys::{OBJECT_SUFFIX, alias_base, child_name, dir_prefix, raw_key};
use super::session::Session;
use super::time::parse_iso8601;
use fx_core::{EntryKind, FsError, FsResult, Listing, RemotePath, Stat};
use reqwest::header::{CONTENT_LENGTH, LAST_MODIFIED};
use rusty_s3::actions::list_objects_v2::ListObjectsContent;
use rusty_s3::actions::{ListObjectsV2, ListObjectsV2Response};
use std::collections::HashSet;
use std::time::SystemTime;

pub(super) const PAGE_SIZE: usize = 1000;

/// What a HEAD request tells about an object.
pub(super) struct ObjectInfo {
    pub(super) size: u64,
    pub(super) modified: Option<SystemTime>,
}

#[derive(Default)]
struct Collected {
    objects: Vec<ListObjectsContent>,
    prefixes: Vec<String>,
}

impl Session {
    pub(super) async fn list_page(
        &self,
        prefix: &str,
        token: Option<&str>,
        max_keys: usize,
        delimiter: bool,
    ) -> FsResult<ListObjectsV2Response> {
        let mut action = self.bucket.list_objects_v2(Some(&self.creds));
        action.with_prefix(prefix.to_owned());
        action.with_max_keys(max_keys);
        if delimiter {
            action.with_delimiter("/");
        }
        if let Some(token) = token {
            action.with_continuation_token(token.to_owned());
        }
        let body = self.send_text(self.request(&action)).await?;
        ListObjectsV2::parse_response(&body)
            .map_err(|e| FsError::Protocol(format!("unreadable listing: {e}")))
    }

    pub(super) async fn probe_root(&self) -> FsResult<()> {
        self.list_page(&self.root, None, 1, true).await.map(drop)
    }

    pub(super) async fn has_prefix(&self, prefix: &str) -> FsResult<bool> {
        let page = self.list_page(prefix, None, 1, false).await?;
        Ok(!page.contents.is_empty())
    }

    /// `None` when there is no such object.
    pub(super) async fn head(&self, key: &str) -> FsResult<Option<ObjectInfo>> {
        let action = self.bucket.head_object(Some(&self.creds), key);
        let response = match self.send(self.request(&action)).await {
            Ok(response) => response,
            Err(FsError::NotFound) => return Ok(None),
            Err(e) => return Err(e),
        };
        let header = |name| response.headers().get(name)?.to_str().ok();
        Ok(Some(ObjectInfo {
            size: header(CONTENT_LENGTH)
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            modified: header(LAST_MODIFIED).and_then(|v| httpdate::parse_http_date(v).ok()),
        }))
    }

    /// True when `name` exists both as an object and as a folder, which is when a display alias is needed.
    async fn collides(&self, parent: &RemotePath, name: &str) -> FsResult<bool> {
        let path = parent
            .join(name)
            .map_err(|e| FsError::Protocol(e.to_string()))?;
        if self.head(&raw_key(&self.root, &path)).await?.is_none() {
            return Ok(false);
        }
        self.has_prefix(&dir_prefix(&self.root, &path)).await
    }

    /// The key of the existing object a path names, resolving the `(object)` display alias.
    pub(super) async fn object_key(&self, path: &RemotePath) -> FsResult<String> {
        let literal = raw_key(&self.root, path);
        let base = path.file_name().and_then(alias_base);
        let (Some(base), Some(parent)) = (base, path.parent()) else {
            return Ok(literal);
        };
        if self.head(&literal).await?.is_some() {
            return Ok(literal);
        }
        if !self.collides(&parent, base).await? {
            return Ok(literal);
        }
        let aliased = parent
            .join(base)
            .map_err(|e| FsError::Protocol(e.to_string()))?;
        Ok(raw_key(&self.root, &aliased))
    }

    async fn collect(&self, dir: &str) -> FsResult<Collected> {
        let mut all = Collected::default();
        let mut token: Option<String> = None;
        loop {
            let page = self
                .list_page(dir, token.as_deref(), PAGE_SIZE, true)
                .await?;
            all.objects.extend(page.contents);
            all.prefixes
                .extend(page.common_prefixes.into_iter().map(|p| p.prefix));
            token = page.next_continuation_token;
            if token.is_none() {
                return Ok(all);
            }
        }
    }

    pub(super) fn list_dir(&self, path: &RemotePath) -> FsResult<Listing> {
        let dir = dir_prefix(&self.root, path);
        let collected = self.block(self.collect(&dir))?;
        let (listing, marker) = build_listing(&dir, &collected)?;
        if listing.is_empty() && !marker && !path.is_root() {
            return Err(FsError::NotFound);
        }
        Ok(listing)
    }

    pub(super) fn stat_path(&self, path: &RemotePath) -> FsResult<Stat> {
        self.block(self.stat_async(path))
    }

    async fn stat_async(&self, path: &RemotePath) -> FsResult<Stat> {
        let folder = dir_prefix(&self.root, path);
        if path.is_root() || self.has_prefix(&folder).await? {
            return Ok(entry_stat(EntryKind::Dir, None, None));
        }
        let key = self.object_key(path).await?;
        let info = self.head(&key).await?.ok_or(FsError::NotFound)?;
        Ok(entry_stat(EntryKind::File, Some(info.size), info.modified))
    }

    pub(super) async fn exists(&self, path: &RemotePath) -> FsResult<bool> {
        match self.stat_async(path).await {
            Ok(_) => Ok(true),
            Err(FsError::NotFound) => Ok(false),
            Err(e) => Err(e),
        }
    }
}

fn entry_stat(kind: EntryKind, size: Option<u64>, modified: Option<SystemTime>) -> Stat {
    Stat {
        kind,
        size,
        modified,
        created: None,
        mode: None,
    }
}

fn push_entry(
    listing: &mut Listing,
    name: &str,
    kind: EntryKind,
    object: Option<&ListObjectsContent>,
) -> FsResult<()> {
    listing.push(name.as_ref(), kind, name.starts_with('.'), 0)?;
    let Some(entry) = listing.entries.last_mut() else {
        return Ok(());
    };
    entry.size = object.and_then(|o| o.size);
    entry.modified = object
        .and_then(|o| o.last_modified.as_deref())
        .and_then(parse_iso8601);
    Ok(())
}

/// One key a bucket allows but a file system cannot show must not hide the rest of the folder.
/// The key is not logged: it can hold anything.
fn shown_name<'a>(dir: &str, key: &'a str) -> Option<&'a str> {
    let name = child_name(dir, key);
    if name.is_err() {
        log::warn!(
            "s3: skipping a key of {} bytes that cannot be shown as a name",
            key.len()
        );
    }
    name.ok()
}

/// Folders first, then objects; an object named like a folder gets the alias. The flag says whether
/// the folder's own zero-byte marker was among the keys.
fn build_listing(dir: &str, collected: &Collected) -> FsResult<(Listing, bool)> {
    let mut listing = Listing::default();
    let mut folders = HashSet::new();
    for prefix in &collected.prefixes {
        let Some(name) = shown_name(dir, prefix) else {
            continue;
        };
        push_entry(&mut listing, name, EntryKind::Dir, None)?;
        folders.insert(name);
    }
    let mut marker = false;
    for object in &collected.objects {
        if object.key == dir {
            marker = true;
            continue;
        }
        let Some(name) = shown_name(dir, &object.key) else {
            continue;
        };
        let shown = if folders.contains(name) {
            format!("{name}{OBJECT_SUFFIX}")
        } else {
            name.to_owned()
        };
        push_entry(&mut listing, &shown, EntryKind::File, Some(object))?;
    }
    Ok((listing, marker))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(key: &str, size: u64) -> ListObjectsContent {
        ListObjectsContent {
            etag: None,
            key: key.to_owned(),
            last_modified: Some("2009-10-12T17:50:30.000Z".to_owned()),
            owner: None,
            size: Some(size),
            storage_class: None,
        }
    }

    fn collected(prefixes: &[&str], objects: Vec<ListObjectsContent>) -> Collected {
        Collected {
            objects,
            prefixes: prefixes.iter().map(|p| (*p).to_owned()).collect(),
        }
    }

    fn shown(listing: &Listing) -> Vec<(String, EntryKind)> {
        listing
            .entries
            .iter()
            .map(|e| (listing.name(e).to_string_lossy().into_owned(), e.kind))
            .collect()
    }

    #[test]
    fn folders_come_first_then_objects_with_metadata() {
        let (listing, marker) = build_listing(
            "d/",
            &collected(&["d/sub/"], vec![object("d/a.txt", 5), object("d/.hid", 1)]),
        )
        .unwrap();
        assert!(!marker);
        assert_eq!(
            shown(&listing),
            [
                ("sub".into(), EntryKind::Dir),
                ("a.txt".into(), EntryKind::File),
                (".hid".into(), EntryKind::File)
            ]
        );
        assert_eq!(listing.entries[1].size, Some(5));
        assert!(listing.entries[1].modified.is_some());
        assert!(listing.entries[2].hidden);
        assert_eq!(listing.entries[0].size, None);
    }

    #[test]
    fn an_object_named_like_a_folder_gets_the_alias() {
        let (listing, _) = build_listing(
            "",
            &collected(&["photo/"], vec![object("photo", 3), object("other", 1)]),
        )
        .unwrap();
        assert_eq!(
            shown(&listing),
            [
                ("photo".into(), EntryKind::Dir),
                ("photo (object)".into(), EntryKind::File),
                ("other".into(), EntryKind::File)
            ]
        );
    }

    #[test]
    fn the_folder_marker_is_reported_and_not_listed() {
        let (listing, marker) =
            build_listing("d/", &collected(&[], vec![object("d/", 0)])).unwrap();
        assert!(marker);
        assert!(listing.is_empty());
    }

    #[test]
    fn keys_that_cannot_be_shown_do_not_hide_the_rest() {
        let (listing, _) = build_listing(
            "d/",
            &collected(
                &["d/bad\u{1}/", "d/good/"],
                vec![
                    object("d/x/y", 1),
                    object("d/tab\there", 1),
                    object("elsewhere", 1),
                    object("d/ok", 1),
                ],
            ),
        )
        .unwrap();
        assert_eq!(
            shown(&listing),
            [
                ("good".into(), EntryKind::Dir),
                ("ok".into(), EntryKind::File)
            ]
        );
    }

    #[test]
    fn an_object_without_size_or_date_lists_without_them() {
        let mut bare = object("a", 0);
        bare.size = None;
        bare.last_modified = Some("garbage".to_owned());
        let (listing, _) = build_listing("", &collected(&[], vec![bare])).unwrap();
        assert_eq!(
            (listing.entries[0].size, listing.entries[0].modified),
            (None, None)
        );
    }
}
