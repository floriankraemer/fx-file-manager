//! Stills of binary files from the operating system's thumbnailers, which know PDF, Office and video.

use super::loader::{Cancel, Outcome, PreviewLoader, Source};
use super::{PREVIEW_MAX_DIM, Preview};
use fx_thumbs::{DecodedImage, Request, ThumbError, Thumbnailer};

pub(super) struct PosterLoader;

impl PreviewLoader for PosterLoader {
    /// The OS call cannot be interrupted, so a cancelled result is dropped once it returns.
    fn load(&self, source: &Source, cancel: &Cancel) -> Outcome {
        let size = source.size();
        let request = Request {
            path: source.path,
            modified: source.meta.modified().ok(),
            size,
            px: PREVIEW_MAX_DIM,
        };
        let rendered = Thumbnailer::new().preview(&request);
        if cancel.is_cancelled() {
            return Outcome::Cancelled;
        }
        poster_or_pass(rendered, size)
    }
}

/// Any failure leaves the file a plain binary: a missing thumbnailer is the normal case, not an error.
fn poster_or_pass(rendered: Result<DecodedImage, ThumbError>, size: u64) -> Outcome {
    match rendered {
        Ok(image) => Outcome::Done(Preview::Poster {
            width: image.width,
            height: image.height,
            rgba: image.rgba,
            size,
        }),
        Err(_) => Outcome::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image() -> DecodedImage {
        DecodedImage {
            width: 1,
            height: 1,
            source_width: 1,
            source_height: 1,
            rgba: vec![1, 2, 3, 255],
        }
    }

    #[test]
    fn a_rendered_still_becomes_a_poster() {
        let preview = poster_or_pass(Ok(image()), 9);
        assert!(
            matches!(
                preview,
                Outcome::Done(Preview::Poster {
                    width: 1,
                    size: 9,
                    ..
                })
            ),
            "{preview:?}"
        );
    }

    #[test]
    fn every_failure_passes() {
        for error in [
            ThumbError::Unsupported,
            ThumbError::TooLarge,
            ThumbError::Decode("x".into()),
        ] {
            assert!(matches!(poster_or_pass(Err(error), 5), Outcome::Pass));
        }
    }
}
