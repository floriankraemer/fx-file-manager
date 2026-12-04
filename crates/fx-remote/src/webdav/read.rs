//! Streaming downloads. The body is pulled chunk by chunk, so memory stays bounded.

use super::http::{Call, Session, ensure_success};
use bytes::Bytes;
use fx_core::{ByteRange, FsResult, RemotePath};
use reqwest::Response;
use reqwest::header::RANGE;
use std::io::{self, Read};
use std::sync::Arc;

pub(super) fn open_read(
    session: &Arc<Session>,
    path: &RemotePath,
    range: ByteRange,
) -> FsResult<Box<dyn Read + Send>> {
    if range.len == Some(0) {
        return Ok(Box::new(io::empty()));
    }
    let mut call = Call::new("GET", session.endpoint.url(path, false));
    if let Some(value) = range_header(range) {
        call = call.header(RANGE.as_str(), value);
    }
    let response = session.block(session.send(&call))?;
    if response.status().as_u16() == 416 {
        return Ok(Box::new(io::empty()));
    }
    let response = ensure_success(response)?;
    let skip = bytes_to_skip(range, response.status().as_u16());
    let mut reader: Box<dyn Read + Send> = Box::new(BodyReader::new(session.clone(), response));
    discard(&mut reader, skip)?;
    Ok(match range.len {
        Some(len) => Box::new(reader.take(len)),
        None => reader,
    })
}

fn range_header(range: ByteRange) -> Option<String> {
    match (range.start, range.len) {
        (0, None) => None,
        (start, None) => Some(format!("bytes={start}-")),
        (start, Some(len)) => Some(format!("bytes={start}-{}", start + len - 1)),
    }
}

/// A server that ignores `Range` answers 200 with the whole body, so the leading bytes are read and dropped.
fn bytes_to_skip(range: ByteRange, status: u16) -> u64 {
    if status == 206 { 0 } else { range.start }
}

fn discard(reader: &mut dyn Read, count: u64) -> io::Result<()> {
    io::copy(&mut reader.take(count), &mut io::sink()).map(drop)
}

struct BodyReader {
    session: Arc<Session>,
    response: Response,
    chunk: Bytes,
    offset: usize,
}

impl BodyReader {
    fn new(session: Arc<Session>, response: Response) -> Self {
        Self {
            session,
            response,
            chunk: Bytes::new(),
            offset: 0,
        }
    }

    fn next_chunk(&mut self) -> io::Result<bool> {
        let next = self.session.block(self.response.chunk());
        let chunk =
            next.map_err(|e| io::Error::new(io::ErrorKind::ConnectionReset, e.to_string()))?;
        let Some(chunk) = chunk else {
            return Ok(false);
        };
        self.chunk = chunk;
        self.offset = 0;
        Ok(true)
    }
}

impl Read for BodyReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.offset == self.chunk.len() {
            if !self.next_chunk()? {
                return Ok(0);
            }
        }
        let count = buf.len().min(self.chunk.len() - self.offset);
        buf[..count].copy_from_slice(&self.chunk[self.offset..self.offset + count]);
        self.offset += count;
        Ok(count)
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
        assert_eq!(
            range_header(range(0, Some(1))).as_deref(),
            Some("bytes=0-0")
        );
    }

    #[test]
    fn a_server_that_ignores_range_makes_the_client_skip() {
        let range = ByteRange {
            start: 7,
            len: None,
        };
        assert_eq!(bytes_to_skip(range, 206), 0);
        assert_eq!(bytes_to_skip(range, 200), 7);
    }

    #[test]
    fn discard_drops_exactly_the_requested_prefix() {
        let mut data: &[u8] = b"abcdef";
        discard(&mut data, 4).unwrap();
        assert_eq!(data, b"ef");
    }
}
