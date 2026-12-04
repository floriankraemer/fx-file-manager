//! Streaming reads, including export of Google-native documents.

use super::api::{FILES_URL, url_with};
use super::errors::{fs_to_io, reqwest_error};
use super::model::{Export, Item, ItemKind};
use super::state::Session;
use crate::runtime::RemoteRuntime;
use fx_core::{ByteRange, FsError, FsResult, RemotePath};
use reqwest::Response;
use reqwest::header::RANGE;
use std::io::{self, Read};

const PARTIAL_CONTENT: u16 = 206;

/// Pulls the body chunk by chunk, so memory stays at one network chunk however big the file is.
struct DriveReader {
    rt: &'static RemoteRuntime,
    response: Option<Response>,
    chunk: Vec<u8>,
    pos: usize,
    /// Bytes still to throw away before the wanted range starts.
    skip: u64,
    remaining: Option<u64>,
}

impl DriveReader {
    fn new(rt: &'static RemoteRuntime, response: Response, skip: u64, len: Option<u64>) -> Self {
        Self {
            rt,
            response: Some(response),
            chunk: Vec::new(),
            pos: 0,
            skip,
            remaining: len,
        }
    }

    /// Makes sure unread wanted bytes are buffered; false at the end of the body.
    fn fill(&mut self) -> io::Result<bool> {
        while self.pos >= self.chunk.len() {
            let rt = self.rt;
            let Some(response) = self.response.as_mut() else {
                return Ok(false);
            };
            let next = rt
                .block_on(response.chunk())
                .map_err(|e| fs_to_io(reqwest_error(e)))?;
            let Some(bytes) = next else {
                self.response = None;
                return Ok(false);
            };
            self.chunk = bytes.to_vec();
            self.drop_skipped();
        }
        Ok(true)
    }

    fn drop_skipped(&mut self) {
        let dropped = u64::try_from(self.chunk.len())
            .unwrap_or(u64::MAX)
            .min(self.skip);
        self.skip -= dropped;
        self.pos = usize::try_from(dropped).unwrap_or(self.chunk.len());
    }

    fn wanted(&self, available: usize, room: usize) -> usize {
        let limit = self
            .remaining
            .map_or(usize::MAX, |r| usize::try_from(r).unwrap_or(usize::MAX));
        available.min(room).min(limit)
    }
}

impl Read for DriveReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.remaining == Some(0) || !self.fill()? {
            return Ok(0);
        }
        let take = self.wanted(self.chunk.len() - self.pos, out.len());
        out[..take].copy_from_slice(&self.chunk[self.pos..self.pos + take]);
        self.pos += take;
        if let Some(remaining) = &mut self.remaining {
            *remaining -= take as u64;
        }
        Ok(take)
    }
}

fn range_header(range: ByteRange) -> Option<String> {
    match (range.start, range.len) {
        (0, None) => None,
        (start, None) => Some(format!("bytes={start}-")),
        (start, Some(len)) => Some(format!("bytes={start}-{}", start + len.saturating_sub(1))),
    }
}

impl Session {
    pub async fn open_read(
        &self,
        path: &RemotePath,
        range: ByteRange,
    ) -> FsResult<Box<dyn Read + Send>> {
        if range.len == Some(0) {
            return Ok(Box::new(io::empty()));
        }
        let item = self.resolve(path).await?;
        let (response, skip) = match item.kind {
            ItemKind::File => self.fetch_media(&item, range).await?,
            ItemKind::Export(export) => (self.fetch_export(&item, export).await?, range.start),
            ItemKind::Folder | ItemKind::FolderShortcut => {
                return Err(FsError::Io(io::ErrorKind::IsADirectory.into()));
            }
            ItemKind::Opaque => return Err(FsError::Unsupported),
        };
        Ok(Box::new(DriveReader::new(
            self.rt, response, skip, range.len,
        )))
    }

    /// Returns the response and how many leading bytes of it precede the wanted range.
    async fn fetch_media(&self, item: &Item, range: ByteRange) -> FsResult<(Response, u64)> {
        let base = format!("{FILES_URL}/{}", item.content_id);
        let url = url_with(&base, &[("alt", "media"), ("supportsAllDrives", "true")]);
        let header = range_header(range);
        let response = self
            .api
            .send(|http| {
                let request = http.get(&url);
                match &header {
                    Some(value) => request.header(RANGE, value),
                    None => request,
                }
            })
            .await?;
        let honoured = response.status().as_u16() == PARTIAL_CONTENT;
        Ok((response, if honoured { 0 } else { range.start }))
    }

    async fn fetch_export(&self, item: &Item, export: Export) -> FsResult<Response> {
        let base = format!("{FILES_URL}/{}/export", item.content_id);
        let url = url_with(&base, &[("mimeType", export.mime)]);
        self.api.send(|http| http.get(&url)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_headers() {
        let range = |start, len| ByteRange { start, len };
        assert_eq!(range_header(ByteRange::FULL), None);
        assert_eq!(range_header(range(10, None)).as_deref(), Some("bytes=10-"));
        assert_eq!(
            range_header(range(5, Some(3))).as_deref(),
            Some("bytes=5-7")
        );
    }

    #[test]
    fn an_empty_range_never_underflows() {
        assert_eq!(
            range_header(ByteRange {
                start: 0,
                len: Some(0)
            })
            .as_deref(),
            Some("bytes=0-0")
        );
    }
}
