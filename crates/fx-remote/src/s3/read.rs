//! Streaming reads: one GET, handed out chunk by chunk.

use super::errors::{from_transport, to_io};
use super::session::Session;
use bytes::Bytes;
use fx_core::{ByteRange, FsError, FsResult, RemotePath};
use reqwest::Response;
use reqwest::header::RANGE;
use std::io::{self, Read};
use std::sync::Arc;

struct ObjectReader {
    session: Arc<Session>,
    response: Response,
    chunk: Bytes,
}

impl Read for ObjectReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.chunk.is_empty() {
            let next = self
                .session
                .block(self.response.chunk())
                .map_err(|e| to_io(from_transport(e)))?;
            let Some(next) = next else { return Ok(0) };
            self.chunk = next;
        }
        let len = out.len().min(self.chunk.len());
        out[..len].copy_from_slice(&self.chunk.split_to(len));
        Ok(len)
    }
}

/// The value of the `Range` header, or `None` for the whole object.
fn range_header(range: ByteRange) -> Option<String> {
    match (range.start, range.len) {
        (0, None) => None,
        (start, None) => Some(format!("bytes={start}-")),
        (start, Some(len)) => Some(format!("bytes={start}-{}", start + len.saturating_sub(1))),
    }
}

pub(super) fn open_read(
    session: &Arc<Session>,
    path: &RemotePath,
    range: ByteRange,
) -> FsResult<Box<dyn Read + Send>> {
    if range.len == Some(0) {
        return Ok(Box::new(io::empty()));
    }
    let Some(response) = session.block(get(session, path, range))? else {
        return Ok(Box::new(io::empty()));
    };
    Ok(Box::new(ObjectReader {
        session: Arc::clone(session),
        response,
        chunk: Bytes::new(),
    }))
}

/// `None` when the range starts at or past the end of the object, which reads as nothing.
async fn get(session: &Session, path: &RemotePath, range: ByteRange) -> FsResult<Option<Response>> {
    let key = session.object_key(path).await?;
    let action = session.bucket.get_object(Some(&session.creds), &key);
    let mut request = session.request(&action);
    let header = range_header(range);
    if let Some(header) = &header {
        request = request.header(RANGE, header);
    }
    let response = session.send_unchecked(request).await?;
    if header.is_some() && response.status().as_u16() == 416 {
        return Ok(None);
    }
    let response = Session::ensure_success(response).await?;
    if header.is_some() && response.status().as_u16() != 206 {
        return Err(FsError::Protocol(
            "the server ignored the requested byte range".to_owned(),
        ));
    }
    Ok(Some(response))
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
}
