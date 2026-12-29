//! Thumbnails for the Icons view, taken from the operating system's thumbnail cache where there is one.

use std::path::Path;
use std::time::SystemTime;
use std::{fmt, io};

mod decode;
#[cfg(target_os = "linux")]
mod freedesktop;
mod html;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
mod tumbler;
#[cfg(windows)]
mod windows;

pub use html::{Page, render_page};

/// The edge lengths thumbnails are produced at: the freedesktop `normal`, `large` and `x-large` sizes,
/// so a cache another application filled is hit without rescaling.
pub const BUCKETS: [u32; 3] = [128, 256, 512];

/// The smallest bucket at least `px` wide, or the largest one.
pub fn bucket(px: u32) -> u32 {
    BUCKETS
        .into_iter()
        .find(|b| *b >= px)
        .unwrap_or(BUCKETS[BUCKETS.len() - 1])
}

/// RGBA8 pixels, straight alpha, fitting into a `bucket` square with the source's aspect ratio.
pub struct Thumb {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// What is known about the file from its listing; a cached thumbnail is valid only for the same values.
pub struct Request<'a> {
    pub path: &'a Path,
    pub modified: Option<SystemTime>,
    pub size: u64,
    /// The wanted edge length in physical pixels, snapped with [`bucket`].
    pub px: u32,
}

/// A decoded image for the preview pane: RGBA8, straight alpha, fitted into a square without upscaling.
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    /// The size of the image in the file, orientation applied.
    pub source_width: u32,
    pub source_height: u32,
    pub rgba: Vec<u8>,
}

/// True if [`decode_preview`] handles the file, judged by its extension.
pub fn can_decode(path: &Path) -> bool {
    decode::supports(path)
}

/// Decodes the image at `path` in-process, never through an OS thumbnailer.
pub fn decode_preview(path: &Path, max_dim: u32) -> Result<DecodedImage, ThumbError> {
    decode::preview(path, max_dim)
}

/// Fits straight-alpha RGBA pixels (e.g. a rasterised SVG) into a `max_dim` square without upscaling.
pub fn fit_rgba(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    max_dim: u32,
) -> Result<DecodedImage, ThumbError> {
    let buffer = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| ThumbError::Decode("pixel buffer does not match the image size".into()))?;
    let thumb = decode::fit(image::DynamicImage::ImageRgba8(buffer), max_dim)?;
    Ok(DecodedImage {
        width: thumb.width,
        height: thumb.height,
        source_width: width,
        source_height: height,
        rgba: thumb.rgba,
    })
}

#[derive(Debug)]
pub enum ThumbError {
    /// No thumbnailer handles this kind of file.
    Unsupported,
    /// The file or its pixel count exceeds the decode limits.
    TooLarge,
    Io(io::Error),
    Decode(String),
}

impl fmt::Display for ThumbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ThumbError::Unsupported => f.write_str("no thumbnailer for this file type"),
            ThumbError::TooLarge => f.write_str("file exceeds the thumbnail decode limits"),
            ThumbError::Io(e) => write!(f, "{e}"),
            ThumbError::Decode(e) => write!(f, "cannot decode: {e}"),
        }
    }
}

impl std::error::Error for ThumbError {}

impl From<io::Error> for ThumbError {
    fn from(e: io::Error) -> Self {
        ThumbError::Io(e)
    }
}

/// Produces thumbnails on the calling thread. Holds per-thread OS state, so each worker creates its own.
pub struct Thumbnailer {
    #[cfg(target_os = "linux")]
    cache: Option<freedesktop::Cache>,
    #[cfg(windows)]
    shell: windows::Shell,
}

impl Default for Thumbnailer {
    fn default() -> Self {
        Self::new()
    }
}

impl Thumbnailer {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            cache: freedesktop::Cache::user(),
            #[cfg(windows)]
            shell: windows::Shell::new(),
        }
    }

    /// A still of a file the in-process decoder does not handle (PDF, Office, video), from the OS only.
    /// `request.px` is the wanted edge length; Linux serves the freedesktop sizes, so it is snapped with [`bucket`].
    pub fn preview(&self, request: &Request) -> Result<DecodedImage, ThumbError> {
        let px = if cfg!(target_os = "linux") {
            bucket(request.px)
        } else {
            request.px
        };
        let thumb = self.native(request, px)?;
        Ok(DecodedImage {
            width: thumb.width,
            height: thumb.height,
            source_width: thumb.width,
            source_height: thumb.height,
            rgba: thumb.rgba,
        })
    }

    pub fn thumbnail(&mut self, request: &Request) -> Result<Thumb, ThumbError> {
        let px = bucket(request.px);
        // The OS may have thumbnails switched off; images still get a preview then.
        match self.native(request, px) {
            Err(ThumbError::Unsupported) => decode::thumbnail(request.path, px),
            other => other,
        }
    }

    #[cfg(target_os = "linux")]
    fn native(&self, request: &Request, px: u32) -> Result<Thumb, ThumbError> {
        let cache = self.cache.as_ref().ok_or(ThumbError::Unsupported)?;
        cache.thumbnail(request, px)
    }

    #[cfg(windows)]
    fn native(&self, request: &Request, px: u32) -> Result<Thumb, ThumbError> {
        self.shell.thumbnail(request, px)
    }

    #[cfg(target_os = "macos")]
    fn native(&self, request: &Request, px: u32) -> Result<Thumb, ThumbError> {
        macos::thumbnail(request, px)
    }

    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    fn native(&self, _request: &Request, _px: u32) -> Result<Thumb, ThumbError> {
        Err(ThumbError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_without_a_system_thumbnailer_has_no_preview() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.fxunknown");
        std::fs::write(&path, [0u8, 1, 2, 3]).unwrap();
        let request = Request {
            path: &path,
            modified: std::fs::metadata(&path).unwrap().modified().ok(),
            size: 4,
            px: 1024,
        };
        assert!(matches!(
            Thumbnailer::new().preview(&request),
            Err(ThumbError::Unsupported)
        ));
    }

    #[test]
    fn every_error_says_what_went_wrong() {
        let errors = [
            (ThumbError::Unsupported, "no thumbnailer for this file type"),
            (
                ThumbError::TooLarge,
                "file exceeds the thumbnail decode limits",
            ),
            (io::Error::other("disk gone").into(), "disk gone"),
            (ThumbError::Decode("bad".into()), "cannot decode: bad"),
        ];
        for (error, text) in errors {
            assert_eq!(error.to_string(), text);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_preview_reports_the_thumbnail_size_as_its_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        image::RgbaImage::new(40, 20).save(&path).unwrap();
        let metadata = std::fs::metadata(&path).unwrap();
        let request = Request {
            path: &path,
            modified: metadata.modified().ok(),
            size: metadata.len(),
            px: 100,
        };
        let thumbnailer = Thumbnailer {
            cache: Some(freedesktop::Cache::at(dir.path().join("cache"))),
        };
        let preview = thumbnailer.preview(&request).unwrap();
        assert_eq!((preview.width, preview.height), (40, 20));
        assert_eq!((preview.source_width, preview.source_height), (40, 20));
    }

    // Elsewhere the system renders images itself, at a size of its choosing.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_default_thumbnailer_decodes_images_itself() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        image::RgbaImage::new(4, 4).save(&path).unwrap();
        // No mtime: the system cache is neither read nor written.
        let request = Request {
            path: &path,
            modified: None,
            size: 0,
            px: 128,
        };
        let thumb = Thumbnailer::default().thumbnail(&request).unwrap();
        assert_eq!((thumb.width, thumb.height), (4, 4));
    }

    #[test]
    fn bucket_snaps_up_and_caps_at_the_largest() {
        assert_eq!(bucket(1), 128);
        assert_eq!(bucket(128), 128);
        assert_eq!(bucket(129), 256);
        assert_eq!(bucket(400), 512);
        assert_eq!(bucket(4000), 512);
    }
}
