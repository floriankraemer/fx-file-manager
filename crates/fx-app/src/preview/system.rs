//! Stills of binary files from the operating system's thumbnailers, which know PDF, Office and video.

use super::{PREVIEW_MAX_DIM, Preview};
use fx_thumbs::{DecodedImage, Request, ThumbError, Thumbnailer};
use std::fs::Metadata;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// `None` when the load was cancelled while the OS rendered. The OS call cannot be interrupted, so a
/// cancelled result is dropped once it returns.
pub fn load_poster(
    path: &Path,
    meta: &Metadata,
    cancel: &AtomicU64,
    generation: u64,
) -> Option<Preview> {
    let size = meta.len();
    let request = Request {
        path,
        modified: meta.modified().ok(),
        size,
        px: PREVIEW_MAX_DIM,
    };
    let rendered = Thumbnailer::new().preview(&request);
    if cancel.load(Ordering::Relaxed) != generation {
        return None;
    }
    Some(poster_or_binary(rendered, size))
}

/// Any failure leaves the file a plain binary: a missing thumbnailer is the normal case, not an error.
fn poster_or_binary(rendered: Result<DecodedImage, ThumbError>, size: u64) -> Preview {
    match rendered {
        Ok(image) => Preview::Poster {
            width: image.width,
            height: image.height,
            rgba: image.rgba,
            size,
        },
        Err(_) => Preview::Binary { size },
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
        let preview = poster_or_binary(Ok(image()), 9);
        assert!(
            matches!(
                preview,
                Preview::Poster {
                    width: 1,
                    size: 9,
                    ..
                }
            ),
            "{preview:?}"
        );
    }

    #[test]
    fn every_failure_leaves_a_binary() {
        for error in [
            ThumbError::Unsupported,
            ThumbError::TooLarge,
            ThumbError::Decode("x".into()),
        ] {
            assert!(matches!(
                poster_or_binary(Err(error), 5),
                Preview::Binary { size: 5 }
            ));
        }
    }
}
