//! Writes spool to an anonymous temporary file, then publish with one conditional PUT.
//! S3 needs the length up front and must never show a partial object.

use super::keys::{MAX_SINGLE_REQUEST, raw_key};
use super::session::Session;
use bytes::Bytes;
use fx_core::{FsError, FsResult, FsWriter, RemotePath};
use reqwest::Body;
use reqwest::header::CONTENT_LENGTH;
use rusty_s3::S3Action;
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::sync::Arc;

const UPLOAD_CHUNK: usize = 256 * 1024;

pub(super) fn too_large() -> FsError {
    FsError::Protocol(
        "objects over 5 GiB need a multipart upload, which is not supported yet".to_owned(),
    )
}

struct SpoolWriter {
    session: Arc<Session>,
    key: String,
    spool: BufWriter<File>,
    written: u64,
}

impl Write for SpoolWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.written + data.len() as u64 > MAX_SINGLE_REQUEST {
            return Err(io::Error::other(too_large()));
        }
        let n = self.spool.write(data)?;
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.spool.flush()
    }
}

impl FsWriter for SpoolWriter {
    fn commit(self: Box<Self>) -> FsResult<()> {
        let Self {
            session,
            key,
            spool,
            written,
        } = *self;
        let mut file = spool.into_inner().map_err(|e| e.into_error())?;
        file.seek(SeekFrom::Start(0))?;
        session.block(session.put_new(&key, file_body(file, written), written))
    }
}

pub(super) fn create_new(
    session: &Arc<Session>,
    path: &RemotePath,
    len_hint: Option<u64>,
) -> FsResult<Box<dyn FsWriter>> {
    if len_hint.is_some_and(|len| len > MAX_SINGLE_REQUEST) {
        return Err(too_large());
    }
    if session.block(session.exists(path))? {
        return Err(FsError::AlreadyExists);
    }
    Ok(Box::new(SpoolWriter {
        session: Arc::clone(session),
        key: raw_key(&session.root, path),
        spool: BufWriter::new(tempfile::tempfile()?),
        written: 0,
    }))
}

fn read_chunk(mut file: File) -> io::Result<(File, Vec<u8>)> {
    let mut buffer = vec![0; UPLOAD_CHUNK];
    let n = file.read(&mut buffer)?;
    buffer.truncate(n);
    Ok((file, buffer))
}

async fn next_chunk(file: File) -> Option<(io::Result<Bytes>, Option<File>)> {
    match tokio::task::spawn_blocking(move || read_chunk(file)).await {
        Ok(Ok((_, buffer))) if buffer.is_empty() => None,
        Ok(Ok((file, buffer))) => Some((Ok(Bytes::from(buffer)), Some(file))),
        Ok(Err(e)) => Some((Err(e), None)),
        Err(e) => Some((Err(io::Error::other(e)), None)),
    }
}

fn file_body(file: File, len: u64) -> Body {
    if len == 0 {
        return Body::from(Vec::new());
    }
    let chunks =
        futures_util::stream::unfold(Some(file), |state| async move { next_chunk(state?).await });
    Body::wrap_stream(chunks)
}

impl Session {
    /// Stores `body` under `key` unless the key exists. The `If-None-Match` header makes the server
    /// refuse with 412 instead of replacing; the caller has already checked, this closes the race.
    pub(super) async fn put_new(&self, key: &str, body: Body, len: u64) -> FsResult<()> {
        let mut action = self.bucket.put_object(Some(&self.creds), key);
        action.headers_mut().insert("if-none-match", "*");
        let request = self
            .request(&action)
            .header("if-none-match", "*")
            .header(CONTENT_LENGTH, len)
            .body(body);
        self.send(request).await.map(drop)
    }
}
