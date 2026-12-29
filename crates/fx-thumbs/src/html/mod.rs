//! A still image of an HTML page, taken by a browser already installed on the system, run headless.

mod browser;
mod page;
mod process;

use crate::{DecodedImage, ThumbError};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 3000;
const TIMEOUT: Duration = Duration::from_secs(5);
/// Blank rows kept below the content of a short page.
const MARGIN: usize = 16;
const MIN_HEIGHT: usize = 64;

pub struct Page<'a> {
    pub html: &'a str,
    /// Where relative style sheets, images and fonts are looked up.
    pub base_dir: &'a Path,
}

/// Renders `page` without running its scripts or reaching the network. `cancelled` is polled while waiting.
pub fn render_page(page: &Page, cancelled: &dyn Fn() -> bool) -> Result<DecodedImage, ThumbError> {
    let browser = browser::find().ok_or(ThumbError::Unsupported)?;
    let dir = browser.scratch_dir()?;
    let wrapper = dir.path().join("wrapper.html");
    let base_dir = std::path::absolute(page.base_dir)?;
    // `file:` on Windows would allow \\\\host\\share URLs, which leak the user's NTLM credentials.
    let local_files = !cfg!(windows);
    std::fs::write(
        &wrapper,
        page::wrapper_document(page.html, &base_dir, local_files),
    )?;
    browser.prepare_profile(dir.path())?;
    let mut command = Command::new(&browser.path);
    command.args(browser.arguments(dir.path(), &page::file_url(&wrapper)));
    process::run(&mut command, TIMEOUT, cancelled)?;
    let mut image = crate::decode_preview(&dir.path().join(browser::SCREENSHOT), u32::MAX)?;
    crop_blank_tail(&mut image);
    Ok(image)
}

/// Cuts the single-coloured area below a page shorter than the window.
fn crop_blank_tail(image: &mut DecodedImage) {
    let row = image.width as usize * 4;
    let Some(&background) = image.rgba.last_chunk::<4>() else {
        return;
    };
    let content = image
        .rgba
        .chunks_exact(row)
        .rposition(|r| r.as_chunks::<4>().0.iter().any(|p| *p != background))
        .map_or(0, |last| last + 1);
    let keep = (content + MARGIN)
        .max(MIN_HEIGHT)
        .min(image.height as usize);
    image.rgba.truncate(keep * row);
    image.height = keep as u32;
    image.source_height = image.height;
}
