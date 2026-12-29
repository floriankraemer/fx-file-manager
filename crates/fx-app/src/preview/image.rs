//! Raster and SVG decoding for the preview pane.

use super::loader::{Cancel, Outcome, PreviewLoader, Source};
use super::{PREVIEW_IMAGE_MAX_FILE, PREVIEW_MAX_DIM, Preview};
use fx_thumbs::{DecodedImage, ThumbError};
use std::path::Path;

/// Vector files are parsed in full, so they get a much lower cap than bitmaps, which are limited by pixels.
const SVG_MAX_FILE: u64 = 8 * 1024 * 1024;

pub(super) struct ImageLoader;

impl PreviewLoader for ImageLoader {
    fn load(&self, source: &Source, cancel: &Cancel) -> Outcome {
        let svg = is_svg(source.path);
        if !svg && !fx_thumbs::can_decode(source.path) {
            return Outcome::Pass;
        }
        let size = source.size();
        let limit = if svg {
            SVG_MAX_FILE
        } else {
            PREVIEW_IMAGE_MAX_FILE
        };
        if size > limit {
            return Outcome::Done(Preview::TooLarge { size });
        }
        let decoded = if svg {
            decode_svg(source.path)
        } else {
            fx_thumbs::decode_preview(source.path, PREVIEW_MAX_DIM)
        };
        if cancel.is_cancelled() {
            return Outcome::Cancelled;
        }
        Outcome::Done(image_or_error(decoded, size))
    }
}

fn is_svg(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

fn image_or_error(decoded: Result<DecodedImage, ThumbError>, size: u64) -> Preview {
    match decoded {
        Ok(image) => Preview::Image {
            width: image.width,
            height: image.height,
            source_width: image.source_width,
            source_height: image.source_height,
            rgba: image.rgba,
            size,
        },
        Err(ThumbError::TooLarge) => Preview::TooLarge { size },
        Err(ThumbError::Unsupported) => Preview::Unsupported { size },
        Err(e) => Preview::Failed(e.to_string()),
    }
}

fn decode_svg(path: &Path) -> Result<DecodedImage, ThumbError> {
    let bytes = std::fs::read(path)?;
    let icon = icon_theme::rasterise_svg(&bytes).map_err(|e| ThumbError::Decode(e.to_string()))?;
    let mut rgba = icon.pixels;
    unpremultiply(&mut rgba);
    fx_thumbs::fit_rgba(icon.width, icon.height, rgba, PREVIEW_MAX_DIM)
}

/// The rasteriser yields premultiplied alpha; the preview contract is straight alpha.
fn unpremultiply(rgba: &mut [u8]) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for channel in &mut pixel[..3] {
            *channel = (u16::from(*channel) * 255 / alpha).min(255) as u8;
        }
    }
}
