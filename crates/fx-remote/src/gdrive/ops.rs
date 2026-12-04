//! Changes to the tree: mkdir, rename and move, trash, server-side copy.

use super::api::{ABOUT_URL, FILES_URL, url_with};
use super::model::{FOLDER_MIME, Item, ItemKind, drive_scope};
use super::state::Session;
use super::tree::{ensure_mutable, writable_parent};
use fx_core::{FsError, FsResult, RemotePath, RemoveMode};
use reqwest::Method;
use serde_json::json;
use std::io;

const ALL_DRIVES: (&str, &str) = ("supportsAllDrives", "true");
const ID_ONLY: (&str, &str) = ("fields", "id");

/// A move needs both ends in one real Drive, and a parent Drive knows about.
fn ensure_movable(item: &Item, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
    let scope = drive_scope(from);
    if item.parent_id.starts_with('@') || scope.is_none() || scope != drive_scope(to) {
        return Err(FsError::Unsupported);
    }
    Ok(())
}

impl Session {
    pub async fn mkdir(&self, path: &RemotePath) -> FsResult<()> {
        let (parent, name) = self.resolve_parent(path).await?;
        writable_parent(&parent)?;
        self.ensure_free(&parent, &name).await?;
        let parent_id = self.real_id(&parent.content_id).await?;
        let body = json!({ "name": name, "mimeType": FOLDER_MIME, "parents": [parent_id] });
        let url = url_with(FILES_URL, &[ALL_DRIVES, ID_ONLY]);
        self.api.send_json(Method::POST, &url, &body).await?;
        self.invalidate(&parent.content_id);
        Ok(())
    }

    /// Renames, and moves when the new parent differs. Never replaces an existing name.
    pub async fn rename(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        let item = self.resolve(from).await?;
        ensure_mutable(&item)?;
        let (target, new_name) = self.resolve_parent(to).await?;
        writable_parent(&target)?;
        self.ensure_free(&target, &new_name).await?;
        let target_id = self.real_id(&target.content_id).await?;
        let url = if item.parent_id == target_id {
            url_with(&format!("{FILES_URL}/{}", item.id), &[ALL_DRIVES, ID_ONLY])
        } else {
            ensure_movable(&item, from, to)?;
            let params = [
                ALL_DRIVES,
                ID_ONLY,
                ("addParents", target_id.as_str()),
                ("removeParents", item.parent_id.as_str()),
            ];
            url_with(&format!("{FILES_URL}/{}", item.id), &params)
        };
        let body = json!({ "name": item.drive_name_for(&new_name) });
        self.api.send_json(Method::PATCH, &url, &body).await?;
        self.invalidate(&item.parent_id);
        self.invalidate(&target.content_id);
        Ok(())
    }

    /// Moves to the Drive trash, where the user can still restore it. A shortcut goes alone, never its target.
    pub async fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
        let item = self.resolve(path).await?;
        ensure_mutable(&item)?;
        self.check_remove_mode(&item, mode).await?;
        let url = url_with(&format!("{FILES_URL}/{}", item.id), &[ALL_DRIVES, ID_ONLY]);
        self.api
            .send_json(Method::PATCH, &url, &json!({ "trashed": true }))
            .await?;
        self.invalidate(&item.parent_id);
        Ok(())
    }

    async fn check_remove_mode(&self, item: &Item, mode: RemoveMode) -> FsResult<()> {
        let is_folder = item.kind == ItemKind::Folder;
        match mode {
            RemoveMode::File if is_folder => Err(FsError::Io(io::ErrorKind::IsADirectory.into())),
            RemoveMode::EmptyDir if !is_folder => {
                Err(FsError::Io(io::ErrorKind::NotADirectory.into()))
            }
            RemoveMode::EmptyDir if !self.children(&item.content_id).await?.is_empty() => {
                Err(FsError::Io(io::ErrorKind::DirectoryNotEmpty.into()))
            }
            _ => Ok(()),
        }
    }

    /// Copies a file inside one Drive without moving its bytes. Folders and Google documents are left to
    /// the caller's read-and-write path: Drive cannot copy folders, and a copied document would keep no export name.
    pub async fn server_copy(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        let item = self.resolve(from).await?;
        let scope = drive_scope(from);
        if item.kind != ItemKind::File || scope.is_none() || scope != drive_scope(to) {
            return Err(FsError::Unsupported);
        }
        let (target, name) = self.resolve_parent(to).await?;
        writable_parent(&target)?;
        self.ensure_free(&target, &name).await?;
        let target_id = self.real_id(&target.content_id).await?;
        let url = url_with(
            &format!("{FILES_URL}/{}/copy", item.content_id),
            &[ALL_DRIVES, ID_ONLY],
        );
        let body = json!({ "name": name, "parents": [target_id] });
        self.api.send_json(Method::POST, &url, &body).await?;
        self.invalidate(&target.content_id);
        Ok(())
    }

    pub async fn keep_alive(&self) -> FsResult<()> {
        let url = url_with(ABOUT_URL, &[("fields", "user(emailAddress)")]);
        self.api.send(|http| http.get(&url)).await?;
        Ok(())
    }
}
