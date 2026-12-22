//! Asynchronous, cancellable file previews for the preview pane.

mod cache;
mod image;
mod previewer;
mod system;
mod text;

pub use previewer::{PREVIEW_DEBOUNCE, Previewer};
pub use text::{decode_text, detect_bom, is_binary};

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub const PREVIEW_MAX_BYTES: usize = 256 * 1024;
pub const PREVIEW_MAX_DIM: u32 = 1024;
pub const PREVIEW_CHUNK: usize = 64 * 1024;
/// Larger images are not decoded at all.
pub const PREVIEW_IMAGE_MAX_FILE: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

impl TextEncoding {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
        }
    }
}

#[derive(Debug)]
pub enum Preview {
    Text {
        text: String,
        truncated: bool,
        encoding: TextEncoding,
        size: u64,
    },
    Image {
        width: u32,
        height: u32,
        source_width: u32,
        source_height: u32,
        rgba: Vec<u8>,
        size: u64,
    },
    Binary {
        size: u64,
    },
    /// A still the operating system rendered of a file the decoder cannot read: a PDF page, a video frame.
    Poster {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        size: u64,
    },
    TooLarge {
        size: u64,
    },
    /// Not a regular file, or an image format the decoder rejects.
    Unsupported {
        size: u64,
    },
    /// Permission denied, vanished, corrupt: the message of the underlying error.
    Failed(String),
}

#[derive(Clone, Debug, Default)]
pub enum PreviewContent {
    #[default]
    Empty,
    Loading,
    /// Network storage: nothing is read until the user asks.
    NeedsConfirm,
    Ready(Arc<Preview>),
}

/// Builds the preview of the file at `path`, blocking. `None` when `cancel` no longer holds `generation`.
pub fn load_preview(path: &Path, cancel: &AtomicU64, generation: u64) -> Option<Preview> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(e) => return Some(Preview::Failed(e.to_string())),
    };
    let size = meta.len();
    if !meta.is_file() {
        return Some(Preview::Unsupported { size });
    }
    if image::is_image(path) {
        return image::load_image(path, size, cancel, generation);
    }
    let preview = match load_text(path, size, cancel, generation) {
        Ok(preview) => preview?,
        Err(e) => Preview::Failed(e.to_string()),
    };
    match preview {
        Preview::Binary { .. } => system::load_poster(path, &meta, cancel, generation),
        other => Some(other),
    }
}

fn load_text(
    path: &Path,
    size: u64,
    cancel: &AtomicU64,
    generation: u64,
) -> io::Result<Option<Preview>> {
    let Some((head, truncated)) = read_head(&mut File::open(path)?, cancel, generation)? else {
        return Ok(None);
    };
    let (encoding, _) = detect_bom(&head);
    if encoding == TextEncoding::Utf8 && is_binary(&head) {
        return Ok(Some(Preview::Binary { size }));
    }
    let head = if truncated {
        text::trim_partial(&head)
    } else {
        &head[..]
    };
    let (text, encoding) = decode_text(head);
    Ok(Some(Preview::Text {
        text,
        truncated,
        encoding,
        size,
    }))
}

/// Reads up to [`PREVIEW_MAX_BYTES`] in chunks, checking for cancellation between them.
/// The flag says the file continues past what was read.
fn read_head(
    file: &mut File,
    cancel: &AtomicU64,
    generation: u64,
) -> io::Result<Option<(Vec<u8>, bool)>> {
    let limit = PREVIEW_MAX_BYTES + 1;
    let mut buf = Vec::new();
    while buf.len() < limit {
        if cancel.load(Ordering::Relaxed) != generation {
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
    let truncated = buf.len() > PREVIEW_MAX_BYTES;
    buf.truncate(PREVIEW_MAX_BYTES);
    Ok(Some((buf, truncated)))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod edge_tests {
    use super::TextEncoding;

    #[test]
    fn every_encoding_is_named() {
        use TextEncoding::*;
        assert_eq!(
            [Utf8, Utf8Bom, Utf16Le, Utf16Be].map(|e| e.label()),
            ["UTF-8", "UTF-8 BOM", "UTF-16 LE", "UTF-16 BE"]
        );
    }
}
