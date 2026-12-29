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

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A short page is 4 pixels wide and `height` high: white, with one dark row at `content`.
    fn image(height: usize, content: Option<usize>) -> DecodedImage {
        let mut rgba = vec![255; 4 * 4 * height];
        if let Some(row) = content {
            rgba[row * 16] = 0;
        }
        DecodedImage {
            width: 4,
            height: height as u32,
            source_width: 4,
            source_height: height as u32,
            rgba,
        }
    }

    fn cropped_height(height: usize, content: Option<usize>) -> u32 {
        let mut image = image(height, content);
        crop_blank_tail(&mut image);
        assert_eq!(image.rgba.len(), 16 * image.height as usize);
        assert_eq!(image.source_height, image.height);
        image.height
    }

    #[test]
    fn a_short_page_is_cut_below_its_content() {
        assert_eq!(cropped_height(3000, Some(100)), 101 + MARGIN as u32);
    }

    #[test]
    fn a_full_page_keeps_its_height() {
        assert_eq!(cropped_height(3000, Some(2999)), 3000);
    }

    #[test]
    fn a_blank_page_keeps_a_minimal_height() {
        assert_eq!(cropped_height(3000, None), MIN_HEIGHT as u32);
    }

    fn contains(image: &DecodedImage, color: [u8; 3]) -> bool {
        image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] == color)
    }

    #[test]
    #[ignore = "needs an installed browser"]
    fn an_installed_browser_runs_no_script_and_makes_no_request() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let html = format!(
            r#"<meta http-equiv="refresh" content="0;url={url}/refresh">
<link rel="preconnect" href="{url}"><link rel="prefetch" href="{url}/prefetch">
<link rel="stylesheet" href="{url}/style.css">
<div style="width:100px;height:100px;background:#00f"></div>
<script>document.write('<div style="width:100px;height:100px;background:#f00"></div>')</script>
<script src="{url}/script.js"></script><img src="{url}/image.png">
<iframe src="{url}/frame"></iframe><object data="{url}/object"></object>"#
        );
        let dir = tempfile::tempdir().unwrap();
        let page = Page {
            html: &html,
            base_dir: dir.path(),
        };
        let image = render_page(&page, &|| false).unwrap();
        assert!(contains(&image, [0, 0, 255]), "the page was not drawn");
        assert!(!contains(&image, [255, 0, 0]), "a script ran");
        assert_eq!(
            server.accept().map(|_| ()).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock,
            "a request reached the server"
        );
    }
}
