//! In-process thumbnails for common image formats, used where the OS offers no thumbnailer.

use crate::{Thumb, ThumbError};
use fast_image_resize::images::Image;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbaImage};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// Larger files are not decoded: reading them costs more than a preview is worth.
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// Decoders allocate width x height buffers, so arbitrary files are capped by pixel count too.
const MAX_PIXELS: u64 = 100_000_000;
const MAX_ALLOC: u64 = 1024 * 1024 * 1024;

const IMAGE_EXTENSIONS: [&str; 9] = [
    "jpg", "jpeg", "jpe", "png", "gif", "webp", "bmp", "tif", "tiff",
];

/// True if this module can decode the file, judged by its extension.
pub(crate) fn supports(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Decodes the image at `path` and fits it into a `px` square.
pub(crate) fn thumbnail(path: &Path, px: u32) -> Result<Thumb, ThumbError> {
    let (image, _) = decode_source(path, px)?;
    fit(image, px)
}

/// Like [`thumbnail`], also reporting the size of the oriented source image.
pub(crate) fn preview(path: &Path, max_dim: u32) -> Result<crate::DecodedImage, ThumbError> {
    let (image, (source_width, source_height)) = decode_source(path, max_dim)?;
    let thumb = fit(image, max_dim)?;
    Ok(crate::DecodedImage {
        width: thumb.width,
        height: thumb.height,
        source_width,
        source_height,
        rgba: thumb.rgba,
    })
}

/// Decodes at least `px` of the image (JPEGs scaled) and returns it with the full size of the oriented source.
fn decode_source(path: &Path, px: u32) -> Result<(DynamicImage, (u32, u32)), ThumbError> {
    if !supports(path) {
        return Err(ThumbError::Unsupported);
    }
    if std::fs::metadata(path)?.len() > MAX_FILE_BYTES {
        return Err(ThumbError::TooLarge);
    }
    if is_jpeg(path) {
        decode_jpeg(path, px)
    } else {
        decode_any(path)
    }
}

fn oriented_size(w: u32, h: u32, orientation: Orientation) -> (u32, u32) {
    match orientation {
        Orientation::Rotate90
        | Orientation::Rotate270
        | Orientation::Rotate90FlipH
        | Orientation::Rotate270FlipH => (h, w),
        _ => (w, h),
    }
}

fn is_jpeg(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["jpg", "jpeg", "jpe"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    })
}

fn check_pixels(width: u32, height: u32) -> Result<(), ThumbError> {
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(ThumbError::TooLarge);
    }
    Ok(())
}

fn decode_error(e: impl std::fmt::Display) -> ThumbError {
    ThumbError::Decode(e.to_string())
}

/// JPEG through the scaled IDCT: a 24 MP photo decodes at 1/8 size, without ever building the full image.
fn decode_jpeg(path: &Path, px: u32) -> Result<(DynamicImage, (u32, u32)), ThumbError> {
    let mut decoder = jpeg_decoder::Decoder::new(BufReader::new(File::open(path)?));
    decoder.read_info().map_err(decode_error)?;
    let info = decoder.info().ok_or(ThumbError::Unsupported)?;
    let (full_w, full_h) = (u32::from(info.width), u32::from(info.height));
    check_pixels(full_w, full_h)?;
    let target = u16::try_from(px).unwrap_or(u16::MAX);
    decoder.scale(target, target).map_err(decode_error)?;
    let pixels = decoder.decode().map_err(decode_error)?;
    let info = decoder.info().ok_or(ThumbError::Unsupported)?;
    let mut image = jpeg_image(info, pixels)?;
    let orientation = decoder
        .exif_data()
        .and_then(Orientation::from_exif_chunk)
        .unwrap_or(Orientation::NoTransforms);
    image.apply_orientation(orientation);
    Ok((image, oriented_size(full_w, full_h, orientation)))
}

fn jpeg_image(info: jpeg_decoder::ImageInfo, pixels: Vec<u8>) -> Result<DynamicImage, ThumbError> {
    use jpeg_decoder::PixelFormat;
    let (w, h) = (u32::from(info.width), u32::from(info.height));
    let invalid = || ThumbError::Decode("pixel buffer does not match the image size".into());
    let image = match info.pixel_format {
        PixelFormat::RGB24 => {
            DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, pixels).ok_or_else(invalid)?)
        }
        PixelFormat::L8 => {
            DynamicImage::ImageLuma8(image::GrayImage::from_raw(w, h, pixels).ok_or_else(invalid)?)
        }
        PixelFormat::L16 => {
            let wide = pixels
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_be_bytes(*b))
                .collect();
            DynamicImage::ImageLuma16(image::ImageBuffer::from_raw(w, h, wide).ok_or_else(invalid)?)
        }
        PixelFormat::CMYK32 => {
            DynamicImage::ImageRgb8(cmyk_to_rgb(w, h, &pixels).ok_or_else(invalid)?)
        }
    };
    Ok(image)
}

/// jpeg-decoder returns Adobe-inverted CMYK; this is the usual naive conversion, good enough for a preview.
fn cmyk_to_rgb(w: u32, h: u32, cmyk: &[u8]) -> Option<image::RgbImage> {
    let rgb = cmyk
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let k = u16::from(p[3]);
            [0, 1, 2].map(|i| (u16::from(p[i]) * k / 255) as u8)
        })
        .collect();
    image::RgbImage::from_raw(w, h, rgb)
}

fn decode_any(path: &Path) -> Result<(DynamicImage, (u32, u32)), ThumbError> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(decode_error)?;
    let (w, h) = decoder.dimensions();
    check_pixels(w, h)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(decode_error)?;
    image.apply_orientation(orientation);
    Ok((image, oriented_size(w, h, orientation)))
}

/// Scales `image` down to fit into a `px` square, keeping its aspect ratio. Smaller images stay as they are.
pub(crate) fn fit(image: DynamicImage, px: u32) -> Result<Thumb, ThumbError> {
    let rgba = image.into_rgba8();
    let (w, h) = rgba.dimensions();
    if w <= px && h <= px {
        return Ok(into_thumb(rgba));
    }
    let (nw, nh) = fitted(w, h, px);
    let source = DynamicImage::ImageRgba8(rgba);
    let mut target = Image::new(nw, nh, PixelType::U8x4);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
    Resizer::new()
        .resize(&source, &mut target, &options)
        .map_err(decode_error)?;
    Ok(Thumb {
        width: nw,
        height: nh,
        rgba: target.into_vec(),
    })
}

/// Turns one premultiplied RGBA pixel into straight alpha.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn unpremultiply(p: &mut [u8; 4]) {
    let a = u16::from(p[3]);
    if a == 0 || a == 255 {
        return;
    }
    for c in &mut p[..3] {
        *c = (u16::from(*c) * 255 / a).min(255) as u8;
    }
}

fn into_thumb(rgba: RgbaImage) -> Thumb {
    Thumb {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    }
}

/// The size of a `w` x `h` image scaled to fit into a `px` square; never zero.
fn fitted(w: u32, h: u32, px: u32) -> (u32, u32) {
    let scale = f64::from(px) / f64::from(w.max(h));
    let side = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
    (side(w), side(h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, RgbImage};

    fn write(dir: &Path, name: &str, w: u32, h: u32, format: ImageFormat) -> std::path::PathBuf {
        let path = dir.join(name);
        RgbImage::from_fn(w, h, |x, _| Rgb([(x % 256) as u8, 40, 200]))
            .save_with_format(&path, format)
            .unwrap();
        path
    }

    #[test]
    fn fitted_keeps_the_aspect_ratio() {
        assert_eq!(fitted(4000, 3000, 128), (128, 96));
        assert_eq!(fitted(1000, 4000, 256), (64, 256));
        assert_eq!(fitted(10_000, 1, 128), (128, 1));
    }

    #[test]
    fn jpeg_is_decoded_scaled_and_fitted() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "photo.JPG", 2000, 1000, ImageFormat::Jpeg);
        let thumb = thumbnail(&path, 128).unwrap();
        assert_eq!((thumb.width, thumb.height), (128, 64));
        assert_eq!(thumb.rgba.len(), 128 * 64 * 4);
    }

    #[test]
    fn png_is_fitted_and_small_images_are_not_upscaled() {
        let dir = tempfile::tempdir().unwrap();
        let big = write(dir.path(), "big.png", 600, 300, ImageFormat::Png);
        let thumb = thumbnail(&big, 256).unwrap();
        assert_eq!((thumb.width, thumb.height), (256, 128));
        let small = write(dir.path(), "small.png", 40, 20, ImageFormat::Png);
        let thumb = thumbnail(&small, 256).unwrap();
        assert_eq!((thumb.width, thumb.height), (40, 20));
    }

    #[test]
    fn other_files_are_unsupported_and_garbage_fails_to_decode() {
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("notes.txt");
        std::fs::write(&text, "hello").unwrap();
        assert!(matches!(
            thumbnail(&text, 128),
            Err(ThumbError::Unsupported)
        ));
        let fake = dir.path().join("fake.png");
        std::fs::write(&fake, "not a png").unwrap();
        assert!(matches!(thumbnail(&fake, 128), Err(ThumbError::Decode(_))));
    }

    #[test]
    fn quarter_turns_swap_the_sides() {
        use Orientation::*;
        for turned in [Rotate90, Rotate270, Rotate90FlipH, Rotate270FlipH] {
            assert_eq!(oriented_size(3, 2, turned), (2, 3), "{turned:?}");
        }
        for upright in [NoTransforms, Rotate180, FlipHorizontal, FlipVertical] {
            assert_eq!(oriented_size(3, 2, upright), (3, 2), "{upright:?}");
        }
    }

    #[test]
    fn a_file_over_the_byte_limit_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("huge.png");
        // Sparse where the file system allows it: nothing is written.
        File::create(&path)
            .unwrap()
            .set_len(MAX_FILE_BYTES + 1)
            .unwrap();
        assert!(matches!(thumbnail(&path, 128), Err(ThumbError::TooLarge)));
    }

    fn jpeg_of(
        pixel_format: jpeg_decoder::PixelFormat,
        pixels: &[u8],
    ) -> Result<DynamicImage, ThumbError> {
        let info = jpeg_decoder::ImageInfo {
            width: 1,
            height: 1,
            pixel_format,
            coding_process: jpeg_decoder::CodingProcess::DctSequential,
        };
        jpeg_image(info, pixels.to_vec())
    }

    #[test]
    fn every_jpeg_pixel_format_is_converted() {
        use jpeg_decoder::PixelFormat::{CMYK32, L8, L16, RGB24};
        let rgb = |format, pixels| jpeg_of(format, pixels).unwrap().to_rgb8().into_raw();
        assert_eq!(rgb(RGB24, &[1, 2, 3]), [1, 2, 3]);
        assert_eq!(rgb(L8, &[9]), [9, 9, 9]);
        // Big-endian samples.
        assert_eq!(jpeg_of(L16, &[1, 2]).unwrap().to_luma16().into_raw(), [258]);
        // Adobe CMYK is inverted: the key channel scales the other three.
        assert_eq!(rgb(CMYK32, &[255, 100, 0, 51]), [51, 20, 0]);
    }

    #[test]
    fn a_short_jpeg_pixel_buffer_is_a_decode_error() {
        use jpeg_decoder::PixelFormat::{CMYK32, L8, L16, RGB24};
        for format in [RGB24, L8, L16, CMYK32] {
            let result = jpeg_of(format, &[]);
            assert!(matches!(result, Err(ThumbError::Decode(_))), "{format:?}");
        }
    }

    #[test]
    fn oversized_pixel_counts_are_rejected_before_decoding() {
        assert!(matches!(
            check_pixels(20_000, 20_000),
            Err(ThumbError::TooLarge)
        ));
        assert!(check_pixels(10_000, 10_000).is_ok());
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    use image::{Rgb, RgbImage};

    fn png(dir: &Path, w: u32, h: u32) -> std::path::PathBuf {
        let path = dir.join("p.png");
        RgbImage::from_pixel(w, h, Rgb([1, 2, 3]))
            .save(&path)
            .unwrap();
        path
    }

    #[test]
    fn preview_downscales_and_reports_the_source_size() {
        let dir = tempfile::tempdir().unwrap();
        let img = preview(&png(dir.path(), 800, 400), 200).unwrap();
        assert_eq!((img.width, img.height), (200, 100));
        assert_eq!((img.source_width, img.source_height), (800, 400));
        assert_eq!(img.rgba.len(), 200 * 100 * 4);
    }

    #[test]
    fn preview_never_upscales() {
        let dir = tempfile::tempdir().unwrap();
        let img = preview(&png(dir.path(), 30, 20), 1024).unwrap();
        assert_eq!((img.width, img.height), (30, 20));
    }

    #[test]
    fn preview_rejects_unsupported_extensions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "x").unwrap();
        assert!(matches!(preview(&path, 64), Err(ThumbError::Unsupported)));
        assert!(!supports(&path));
    }

    #[test]
    fn fit_rgba_validates_the_buffer_and_scales() {
        assert!(crate::fit_rgba(2, 2, vec![0; 3], 64).is_err());
        let img = crate::fit_rgba(100, 50, vec![255; 100 * 50 * 4], 50).unwrap();
        assert_eq!((img.width, img.height), (50, 25));
        assert_eq!((img.source_width, img.source_height), (100, 50));
    }
}
