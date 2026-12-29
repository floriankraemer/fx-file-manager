//! Asynchronous, cancellable file previews for the preview pane.

mod cache;
mod html;
mod image;
mod loader;
pub mod markdown;
mod previewer;
mod system;
mod text;
mod text_loader;

pub use previewer::{PREVIEW_DEBOUNCE, Previewer};
pub use text::{decode_text, detect_bom, is_binary};

use loader::{Cancel, Outcome, PreviewLoader, Source};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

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
    Markdown {
        document: markdown::Document,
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
    /// An HTML file as an installed browser renders it.
    Page {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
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

/// Whether files that have a rendered form show it or their source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewMode {
    #[default]
    Rendered,
    Source,
}

/// Tried in this order; a file that every loader passes on is binary.
static LOADERS: &[&dyn PreviewLoader] = &[
    &image::ImageLoader,
    &html::HtmlLoader,
    &markdown::MarkdownLoader,
    &text_loader::TextLoader,
    &system::PosterLoader,
];

/// Builds the preview of the file at `path`, blocking. `None` when `cancel` no longer holds `generation`.
pub fn load_preview(
    path: &Path,
    mode: PreviewMode,
    cancel: &AtomicU64,
    generation: u64,
) -> Option<Preview> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(e) => return Some(Preview::Failed(e.to_string())),
    };
    if !meta.is_file() {
        return Some(Preview::Unsupported { size: meta.len() });
    }
    let cancel = Cancel::new(cancel, generation);
    run_loaders(&Source { path, meta }, mode, &cancel)
}

/// Whether the file at `path` has a rendered form besides its source.
fn has_rendered_form(path: &Path) -> bool {
    LOADERS.iter().any(|loader| loader.renders(path))
}

fn run_loaders(source: &Source, mode: PreviewMode, cancel: &Cancel) -> Option<Preview> {
    let wanted = LOADERS
        .iter()
        .filter(|l| mode == PreviewMode::Rendered || !l.renders(source.path));
    for loader in wanted {
        if cancel.is_cancelled() {
            return None;
        }
        match loader.load(source, cancel) {
            Outcome::Done(preview) => return Some(preview),
            Outcome::Pass => {}
            Outcome::Cancelled => return None,
        }
    }
    Some(Preview::Binary {
        size: source.size(),
    })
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
