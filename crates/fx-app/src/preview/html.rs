//! HTML files as a still of the rendered page.

use super::loader::{Cancel, Outcome, PreviewLoader, Source, has_extension};
use super::{Preview, text_loader};
use fx_thumbs::{DecodedImage, Page, ThumbError};
use std::path::Path;

/// Larger pages are shown as source: the whole file has to be handed to the browser.
const HTML_MAX_FILE: usize = 4 * 1024 * 1024;

const EXTENSIONS: [&str; 2] = ["html", "htm"];

pub(super) struct HtmlLoader;

impl PreviewLoader for HtmlLoader {
    fn load(&self, source: &Source, cancel: &Cancel) -> Outcome {
        if !self.renders(source.path) || source.size() > HTML_MAX_FILE as u64 {
            return Outcome::Pass;
        }
        match text_loader::read_decoded(source.path, HTML_MAX_FILE, cancel) {
            Ok(file) => render(&file.text, source, cancel),
            Err(outcome) => outcome,
        }
    }

    fn renders(&self, path: &Path) -> bool {
        has_extension(path, &EXTENSIONS)
    }
}

fn render(html: &str, source: &Source, cancel: &Cancel) -> Outcome {
    let Some(base_dir) = source.path.parent() else {
        return Outcome::Pass;
    };
    let page = Page { html, base_dir };
    let rendered = fx_thumbs::render_page(&page, &|| cancel.is_cancelled());
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    page_or_pass(rendered, source)
}

/// Any failure hands the file on, so its source is shown instead.
fn page_or_pass(rendered: Result<DecodedImage, ThumbError>, source: &Source) -> Outcome {
    match rendered {
        Ok(image) => Outcome::Done(Preview::Page {
            width: image.width,
            height: image.height,
            rgba: image.rgba,
            size: source.size(),
        }),
        // No browser installed is the normal case, not worth a log line.
        Err(ThumbError::Unsupported) => Outcome::Pass,
        Err(e) => {
            log::warn!("cannot render {}: {e}", source.path.display());
            Outcome::Pass
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    fn hand_on(rendered: Result<DecodedImage, ThumbError>) -> Outcome {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.html");
        std::fs::write(&path, "<p>").unwrap();
        let source = Source {
            path: &path,
            meta: std::fs::metadata(&path).unwrap(),
        };
        page_or_pass(rendered, &source)
    }

    #[test]
    fn a_failed_rendering_passes_the_file_on() {
        for error in [
            ThumbError::Unsupported,
            ThumbError::Io(io::ErrorKind::TimedOut.into()),
            ThumbError::Decode("bad screenshot".into()),
        ] {
            assert!(matches!(hand_on(Err(error)), Outcome::Pass));
        }
    }

    #[test]
    fn a_rendered_page_is_the_preview() {
        let image = DecodedImage {
            width: 1,
            height: 1,
            source_width: 1,
            source_height: 1,
            rgba: vec![0; 4],
        };
        assert!(matches!(
            hand_on(Ok(image)),
            Outcome::Done(Preview::Page { size: 3, .. })
        ));
    }
}
