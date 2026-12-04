//! Server-side copy and move: no bytes pass through this machine.

use super::errors::from_status;
use super::keys::{MAX_SINGLE_REQUEST, copy_source, dir_prefix, raw_key};
use super::listing::PAGE_SIZE;
use super::session::Session;
use super::write::too_large;
use fx_core::{FsError, FsResult, RemotePath};
use reqwest::header::CONTENT_LENGTH;
use rusty_s3::S3Action;
use rusty_s3::actions::list_objects_v2::ListObjectsContent;

fn removal_failed(error: FsError) -> FsError {
    FsError::Protocol(format!(
        "copied, but the originals could not be removed: {error}"
    ))
}

fn partial(done: usize, error: FsError) -> FsError {
    if done == 0 {
        return error;
    }
    FsError::Protocol(format!("only {done} objects were copied: {error}"))
}

impl Session {
    pub(super) fn transfer(
        &self,
        from: &RemotePath,
        to: &RemotePath,
        delete_source: bool,
    ) -> FsResult<()> {
        self.block(self.transfer_async(from, to, delete_source))
    }

    async fn transfer_async(
        &self,
        from: &RemotePath,
        to: &RemotePath,
        delete_source: bool,
    ) -> FsResult<()> {
        if from.is_root() || to.is_root() {
            return Err(FsError::Unsupported);
        }
        if self.exists(to).await? {
            return Err(FsError::AlreadyExists);
        }
        if self.has_prefix(&dir_prefix(&self.root, from)).await? {
            return self.transfer_tree(from, to, delete_source).await;
        }
        self.transfer_object(from, to, delete_source).await
    }

    async fn transfer_object(
        &self,
        from: &RemotePath,
        to: &RemotePath,
        delete_source: bool,
    ) -> FsResult<()> {
        let from_key = self.object_key(from).await?;
        let info = self.head(&from_key).await?.ok_or(FsError::NotFound)?;
        if info.size > MAX_SINGLE_REQUEST {
            return Err(too_large());
        }
        self.copy_key(&from_key, &raw_key(&self.root, to)).await?;
        if !delete_source {
            return Ok(());
        }
        self.delete_key(&from_key).await.map_err(|e| {
            FsError::Protocol(format!(
                "copied, but the original could not be removed: {e}"
            ))
        })
    }

    async fn transfer_tree(
        &self,
        from: &RemotePath,
        to: &RemotePath,
        delete_source: bool,
    ) -> FsResult<()> {
        if to.as_str().starts_with(&format!("{}/", from.as_str())) {
            return Err(FsError::Protocol(
                "a folder cannot be copied into itself".to_owned(),
            ));
        }
        let from_prefix = dir_prefix(&self.root, from);
        let to_prefix = dir_prefix(&self.root, to);
        let mut token: Option<String> = None;
        let mut done = 0;
        loop {
            let page = self
                .list_page(&from_prefix, token.as_deref(), PAGE_SIZE, false)
                .await?;
            let keys = self
                .copy_page(&page.contents, &from_prefix, &to_prefix, &mut done)
                .await?;
            if delete_source {
                self.delete_keys(&keys).await.map_err(removal_failed)?;
            }
            token = page.next_continuation_token;
            if token.is_none() {
                return Ok(());
            }
        }
    }

    /// Copies one listing page and returns the source keys, counting copies in `done` for the error report.
    async fn copy_page(
        &self,
        objects: &[ListObjectsContent],
        from_prefix: &str,
        to_prefix: &str,
        done: &mut usize,
    ) -> FsResult<Vec<String>> {
        let mut keys = Vec::with_capacity(objects.len());
        for object in objects {
            if object.size.is_some_and(|size| size > MAX_SINGLE_REQUEST) {
                return Err(partial(*done, too_large()));
            }
            let target = format!("{to_prefix}{}", &object.key[from_prefix.len()..]);
            let copied = self.copy_key(&object.key, &target).await;
            copied.map_err(|e| partial(*done, e))?;
            *done += 1;
            keys.push(object.key.clone());
        }
        Ok(keys)
    }

    /// CopyObject can answer 200 and still carry an error document, so the body is checked too.
    async fn copy_key(&self, from_key: &str, to_key: &str) -> FsResult<()> {
        let source = copy_source(self.bucket.name(), from_key);
        let mut action = self.bucket.put_object(Some(&self.creds), to_key);
        action
            .headers_mut()
            .insert("x-amz-copy-source", source.clone());
        let request = self
            .request(&action)
            .header("x-amz-copy-source", source)
            .header(CONTENT_LENGTH, 0);
        let answer = self.send_text(request).await?;
        if answer.contains("<Error>") {
            return Err(from_status(500, &answer));
        }
        Ok(())
    }
}
