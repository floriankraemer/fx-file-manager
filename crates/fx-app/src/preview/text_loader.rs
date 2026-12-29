//! The head of a file as text.

use super::loader::{Cancel, Outcome, PreviewLoader, Source};
use super::text::{decode_text, detect_bom, is_binary, trim_partial};
use super::{PREVIEW_CHUNK, PREVIEW_MAX_BYTES, Preview, TextEncoding};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

pub(super) struct TextLoader;

impl PreviewLoader for TextLoader {
    fn load(&self, source: &Source, cancel: &Cancel) -> Outcome {
        match read_decoded(source.path, PREVIEW_MAX_BYTES, cancel) {
            Ok(head) => Outcome::Done(Preview::Text {
                text: head.text,
                truncated: head.truncated,
                encoding: head.encoding,
                size: source.size(),
            }),
            Err(outcome) => outcome,
        }
    }
}

/// The head of a text file, decoded.
pub(super) struct Head {
    pub text: String,
    pub truncated: bool,
    pub encoding: TextEncoding,
}

/// The error is what a loader of text files answers when there is no text to show.
pub(super) fn read_decoded(path: &Path, limit: usize, cancel: &Cancel) -> Result<Head, Outcome> {
    let (head, truncated) = match read_head(path, limit, cancel) {
        Ok(Some(read)) => read,
        Ok(None) => return Err(Outcome::Cancelled),
        Err(e) => return Err(Outcome::Done(Preview::Failed(e.to_string()))),
    };
    let (text, encoding) = decode_head(&head, truncated).ok_or(Outcome::Pass)?;
    Ok(Head {
        text,
        truncated,
        encoding,
    })
}

/// `None` when the bytes are binary.
fn decode_head(head: &[u8], truncated: bool) -> Option<(String, TextEncoding)> {
    let (encoding, _) = detect_bom(head);
    if encoding == TextEncoding::Utf8 && is_binary(head) {
        return None;
    }
    let head = if truncated { trim_partial(head) } else { head };
    Some(decode_text(head))
}

/// Reads up to `max` bytes in chunks, checking for cancellation between them; `None` when
/// cancelled. The flag says the file continues past what was read.
fn read_head(path: &Path, max: usize, cancel: &Cancel) -> io::Result<Option<(Vec<u8>, bool)>> {
    let mut file = File::open(path)?;
    let limit = max + 1;
    let mut buf = Vec::new();
    while buf.len() < limit {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let start = buf.len();
        buf.resize(start + PREVIEW_CHUNK.min(limit - start), 0);
        let n = file.read(&mut buf[start..])?;
        buf.truncate(start + n);
        if n == 0 {
            break;
        }
    }
    let truncated = buf.len() > max;
    buf.truncate(max);
    Ok(Some((buf, truncated)))
}
