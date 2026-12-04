//! Creating folders and deleting.

use super::keys::dir_prefix;
use super::listing::PAGE_SIZE;
use super::session::Session;
use fx_core::{FsError, FsResult, RemotePath, RemoveMode};
use reqwest::Body;
use reqwest::header::CONTENT_TYPE;
use rusty_s3::actions::{DeleteObjects, DeleteObjectsResponse, ObjectIdentifier};
use std::io;
use std::sync::atomic::Ordering;

impl Session {
    /// A folder is a zero-byte object named `prefix/`, so it survives while empty.
    pub(super) fn mkdir(&self, path: &RemotePath) -> FsResult<()> {
        if path.is_root() || self.block(self.exists(path))? {
            return Err(FsError::AlreadyExists);
        }
        let key = dir_prefix(&self.root, path);
        self.block(self.put_new(&key, Body::from(Vec::new()), 0))
    }

    pub(super) fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
        if path.is_root() {
            return Err(FsError::Unsupported);
        }
        self.block(async {
            match mode {
                RemoveMode::File => self.remove_file(path).await,
                RemoveMode::EmptyDir => self.remove_empty_dir(path).await,
                RemoveMode::Tree => self.remove_tree(path).await,
            }
        })
    }

    async fn remove_file(&self, path: &RemotePath) -> FsResult<()> {
        let key = self.object_key(path).await?;
        if self.head(&key).await?.is_none() {
            return Err(FsError::NotFound);
        }
        self.delete_key(&key).await
    }

    async fn remove_empty_dir(&self, path: &RemotePath) -> FsResult<()> {
        let prefix = dir_prefix(&self.root, path);
        let page = self.list_page(&prefix, None, 2, false).await?;
        if page.contents.is_empty() {
            return Err(FsError::NotFound);
        }
        if page.contents.iter().any(|object| object.key != prefix) {
            return Err(FsError::Io(io::ErrorKind::DirectoryNotEmpty.into()));
        }
        self.delete_key(&prefix).await
    }

    /// Deletes page by page, so memory stays bounded however large the folder is.
    async fn remove_tree(&self, path: &RemotePath) -> FsResult<()> {
        let prefix = dir_prefix(&self.root, path);
        let mut token: Option<String> = None;
        let mut found = false;
        loop {
            let page = self
                .list_page(&prefix, token.as_deref(), PAGE_SIZE, false)
                .await?;
            found |= !page.contents.is_empty();
            let keys: Vec<String> = page.contents.into_iter().map(|o| o.key).collect();
            self.delete_keys(&keys).await?;
            token = page.next_continuation_token;
            if token.is_none() {
                break;
            }
        }
        if found {
            Ok(())
        } else {
            Err(FsError::NotFound)
        }
    }

    pub(super) async fn delete_key(&self, key: &str) -> FsResult<()> {
        let action = self.bucket.delete_object(Some(&self.creds), key);
        self.send(self.request(&action)).await.map(drop)
    }

    /// One DeleteObjects call per page, or one DELETE per key on a server that lacks it.
    pub(super) async fn delete_keys(&self, keys: &[String]) -> FsResult<()> {
        if keys.is_empty() {
            return Ok(());
        }
        if self.multi_delete.load(Ordering::Relaxed) {
            match self.delete_batch(keys).await {
                Err(FsError::Unsupported) => self.multi_delete.store(false, Ordering::Relaxed),
                done => return done,
            }
        }
        for key in keys {
            self.delete_key(key).await?;
        }
        Ok(())
    }

    async fn delete_batch(&self, keys: &[String]) -> FsResult<()> {
        let objects: Vec<ObjectIdentifier> =
            keys.iter().cloned().map(ObjectIdentifier::new).collect();
        let mut action = DeleteObjects::new(&self.bucket, Some(&self.creds), objects.iter());
        action.set_quiet(true);
        let request = self.request(&action);
        let (body, md5) = action.body_with_md5();
        let request = request
            .header("content-md5", md5)
            .header(CONTENT_TYPE, "application/xml")
            .body(body);
        let answer = self.send_text(request).await?;
        failed_deletes(&answer, keys.len())
    }
}

fn failed_deletes(answer: &str, total: usize) -> FsResult<()> {
    if answer.trim().is_empty() {
        return Ok(());
    }
    let result = DeleteObjectsResponse::parse(answer)
        .map_err(|e| FsError::Protocol(format!("unreadable delete answer: {e}")))?;
    let Some(first) = result.errors.first() else {
        return Ok(());
    };
    Err(FsError::Protocol(format!(
        "{} of {total} objects could not be deleted, first {}: {}",
        result.errors.len(),
        first.key,
        first.code
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NS: &str = "http://s3.amazonaws.com/doc/2006-03-01/";

    #[test]
    fn an_empty_or_clean_answer_is_success() {
        assert!(failed_deletes("", 3).is_ok());
        assert!(failed_deletes("  \n", 3).is_ok());
        let clean = format!("<DeleteResult xmlns=\"{NS}\"></DeleteResult>");
        assert!(failed_deletes(&clean, 3).is_ok());
    }

    #[test]
    fn failures_are_counted_and_the_first_is_named() {
        let answer = format!(
            "<DeleteResult xmlns=\"{NS}\"><Error><Key>a/b</Key><Code>AccessDenied</Code><Message>m</Message></Error><Error><Key>c</Key><Code>Other</Code><Message>m</Message></Error></DeleteResult>"
        );
        let error = failed_deletes(&answer, 5).unwrap_err();
        assert!(
            matches!(&error, FsError::Protocol(t) if t == "2 of 5 objects could not be deleted, first a/b: AccessDenied"),
            "{error:?}"
        );
    }

    #[test]
    fn an_unreadable_answer_is_a_protocol_error() {
        assert!(matches!(
            failed_deletes("<not-xml", 1),
            Err(FsError::Protocol(_))
        ));
    }
}
