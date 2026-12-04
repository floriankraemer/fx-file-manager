//! Uploads. Data is spooled to an anonymous temp file, then sent as one resumable upload in chunks,
//! so memory stays bounded and a dropped writer publishes nothing.

use super::api::{UPLOAD_URL, url_with};
use super::state::Session;
use super::tree::writable_parent;
use fx_core::{FsError, FsResult, FsWriter, RemotePath};
use reqwest::header::{CONTENT_RANGE, CONTENT_TYPE, LOCATION, RANGE};
use serde_json::json;
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::sync::Arc;

/// A multiple of 256 KiB, as the resumable protocol requires for all but the last chunk.
const CHUNK_BYTES: u64 = 8 * 1024 * 1024;
const MAX_STALLED_CHUNKS: u32 = 5;
const INCOMPLETE: u16 = 308;

pub(super) struct DriveWriter {
    session: Arc<Session>,
    parent_id: String,
    name: String,
    spool: BufWriter<File>,
    written: u64,
}

impl Write for DriveWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.spool.write(buf)?;
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.spool.flush()
    }
}

impl FsWriter for DriveWriter {
    fn commit(self: Box<Self>) -> FsResult<()> {
        let Self {
            session,
            parent_id,
            name,
            spool,
            written,
        } = *self;
        let mut file = spool
            .into_inner()
            .map_err(|e| FsError::Io(e.into_error()))?;
        file.seek(SeekFrom::Start(0))?;
        let upload = session.upload(&parent_id, &name, file, written);
        session.rt.block_on(upload)
    }
}

/// Where the next chunk starts, from the `Range: bytes=0-N` header of a 308 answer.
fn next_offset(range_header: Option<&str>) -> u64 {
    range_header
        .and_then(|value| value.rsplit('-').next())
        .and_then(|last| last.trim().parse::<u64>().ok())
        .map_or(0, |last| last + 1)
}

fn read_chunk(file: &mut File, start: u64, end: u64) -> io::Result<Vec<u8>> {
    let mut data = vec![0; usize::try_from(end - start).map_err(io::Error::other)?];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut data)?;
    Ok(data)
}

/// The upload URL carries the authorization, and we add our token to it: only Google may receive both.
fn trusted_upload_url(location: &str) -> bool {
    url::Url::parse(location).is_ok_and(|url| {
        url.scheme() == "https"
            && url
                .host_str()
                .is_some_and(|host| host.ends_with(".googleapis.com"))
    })
}

impl Session {
    /// Checks the name is free and prepares a writer; nothing exists on Drive until `commit`.
    pub async fn begin_write(self: &Arc<Self>, path: &RemotePath) -> FsResult<DriveWriter> {
        let (parent, name) = self.resolve_parent(path).await?;
        writable_parent(&parent)?;
        self.ensure_free(&parent, &name).await?;
        Ok(DriveWriter {
            session: self.clone(),
            parent_id: parent.content_id,
            name,
            spool: BufWriter::new(tempfile::tempfile()?),
            written: 0,
        })
    }

    async fn upload(&self, parent_id: &str, name: &str, mut file: File, len: u64) -> FsResult<()> {
        let parent = self.real_id(parent_id).await?;
        self.ensure_name_free(parent_id, name).await?;
        if len == 0 {
            self.create_empty(&parent, name).await?;
        } else {
            let session_url = self.start_resumable(&parent, name, len).await?;
            self.send_chunks(&session_url, &mut file, len).await?;
        }
        self.invalidate(parent_id);
        Ok(())
    }

    async fn create_empty(&self, parent: &str, name: &str) -> FsResult<()> {
        let url = url_with(
            super::api::FILES_URL,
            &[("supportsAllDrives", "true"), ("fields", "id")],
        );
        let body = json!({ "name": name, "parents": [parent] });
        self.api
            .send_json(reqwest::Method::POST, &url, &body)
            .await?;
        Ok(())
    }

    async fn start_resumable(&self, parent: &str, name: &str, len: u64) -> FsResult<String> {
        let url = url_with(
            UPLOAD_URL,
            &[
                ("uploadType", "resumable"),
                ("supportsAllDrives", "true"),
                ("fields", "id"),
            ],
        );
        let body = json!({ "name": name, "parents": [parent] }).to_string();
        let response = self
            .api
            .send(|http| {
                http.post(&url)
                    .header(CONTENT_TYPE, "application/json; charset=UTF-8")
                    .header("X-Upload-Content-Length", len.to_string())
                    .body(body.clone())
            })
            .await?;
        let location = response
            .headers()
            .get(LOCATION)
            .and_then(|value| value.to_str().ok())
            .filter(|location| trusted_upload_url(location))
            .ok_or_else(|| FsError::Protocol("Drive gave no usable upload session".to_owned()))?;
        Ok(location.to_owned())
    }

    async fn send_chunks(&self, session_url: &str, file: &mut File, len: u64) -> FsResult<()> {
        let mut start = 0;
        let mut stalled = 0;
        loop {
            let end = (start + CHUNK_BYTES).min(len);
            let data = read_chunk(file, start, end)?;
            let content_range = format!("bytes {start}-{}/{len}", end - 1);
            let response = self
                .api
                .send_resumable(|http| {
                    http.put(session_url)
                        .header(CONTENT_RANGE, &content_range)
                        .body(data.clone())
                })
                .await?;
            if response.status().as_u16() != INCOMPLETE {
                return Ok(());
            }
            let persisted = response.headers().get(RANGE).and_then(|v| v.to_str().ok());
            let next = next_offset(persisted);
            stalled = if next > start { 0 } else { stalled + 1 };
            if next >= len || stalled > MAX_STALLED_CHUNKS {
                return Err(FsError::Protocol(
                    "Drive did not accept the upload".to_owned(),
                ));
            }
            start = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_offset_follows_the_confirmed_range() {
        assert_eq!(next_offset(Some("bytes=0-262143")), 262_144);
        assert_eq!(next_offset(Some("bytes=0-0")), 1);
        assert_eq!(next_offset(Some(" bytes=0-99 ")), 100);
    }

    #[test]
    fn without_a_confirmed_range_the_upload_restarts() {
        assert_eq!(next_offset(None), 0);
        assert_eq!(next_offset(Some("garbage")), 0);
        assert_eq!(next_offset(Some("bytes=0-")), 0);
    }

    #[test]
    fn only_https_googleapis_hosts_get_our_token() {
        assert!(trusted_upload_url(
            "https://www.googleapis.com/upload/drive/v3/files?upload_id=x"
        ));
        assert!(trusted_upload_url("https://upload.googleapis.com/x"));
        for url in [
            "http://www.googleapis.com/x",
            "https://googleapis.com.evil.com/x",
            "https://evilgoogleapis.com/x",
            "https://evil.com/?h=.googleapis.com",
            "https://googleapis.com/x",
            "not a url",
            "",
        ] {
            assert!(!trusted_upload_url(url), "{url}");
        }
    }
}
