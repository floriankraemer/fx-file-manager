use super::*;
use ::image::{Rgb, RgbImage};
use std::fs::File;
use std::path::PathBuf;

const GEN: u64 = 1;

fn load(path: &Path) -> Preview {
    load_preview(path, PreviewMode::Rendered, &AtomicU64::new(GEN), GEN).expect("not cancelled")
}

fn write(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn png(dir: &tempfile::TempDir, name: &str, w: u32, h: u32) -> PathBuf {
    let path = dir.path().join(name);
    RgbImage::from_pixel(w, h, Rgb([10, 200, 30]))
        .save(&path)
        .unwrap();
    path
}

fn text(preview: Preview) -> (String, bool, TextEncoding) {
    match preview {
        Preview::Text {
            text,
            truncated,
            encoding,
            ..
        } => (text, truncated, encoding),
        other => panic!("not text: {other:?}"),
    }
}

#[test]
fn small_text_is_returned_whole() {
    let dir = tempfile::tempdir().unwrap();
    let (body, truncated, enc) = text(load(&write(&dir, "a.txt", b"hello\nworld")));
    assert_eq!(
        (body.as_str(), truncated, enc),
        ("hello\nworld", false, TextEncoding::Utf8)
    );
}

#[test]
fn text_over_the_limit_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "big.txt", &vec![b'x'; PREVIEW_MAX_BYTES + 10]);
    let Preview::Text {
        text,
        truncated,
        size,
        ..
    } = load(&path)
    else {
        panic!("not text");
    };
    assert!(truncated);
    assert_eq!(text.len(), PREVIEW_MAX_BYTES);
    assert_eq!(size, (PREVIEW_MAX_BYTES + 10) as u64);
}

#[test]
fn text_of_exactly_the_limit_is_not_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "edge.txt", &vec![b'x'; PREVIEW_MAX_BYTES]);
    assert!(!text(load(&path)).1);
}

#[test]
fn truncation_never_leaves_half_a_character() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = vec![b'x'; PREVIEW_MAX_BYTES - 1];
    bytes.extend("\u{20AC}tail".as_bytes());
    let (body, truncated, _) = text(load(&write(&dir, "cut.txt", &bytes)));
    assert!(truncated);
    assert!(!body.contains('\u{FFFD}'));
}

#[test]
fn utf16_is_recognised_by_its_bom() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend("hi\u{1F600}".encode_utf16().flat_map(u16::to_le_bytes));
    let (body, _, enc) = text(load(&write(&dir, "w.txt", &bytes)));
    assert_eq!((body.as_str(), enc), ("hi\u{1F600}", TextEncoding::Utf16Le));
}

#[test]
fn nul_bytes_make_a_file_binary() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "blob.bin", b"ab\0cd");
    assert!(matches!(load(&path), Preview::Binary { size: 5 }));
}

#[test]
fn empty_file_is_empty_text() {
    let dir = tempfile::tempdir().unwrap();
    let (body, truncated, _) = text(load(&write(&dir, "empty.txt", b"")));
    assert_eq!((body.as_str(), truncated), ("", false));
}

#[test]
fn missing_file_fails() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(load(&dir.path().join("nope")), Preview::Failed(_)));
}

#[test]
fn directory_is_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(load(dir.path()), Preview::Unsupported { .. }));
}

#[test]
fn cancelled_generation_yields_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let cancel = AtomicU64::new(GEN + 1);
    for path in [write(&dir, "a.txt", b"x"), png(&dir, "a.png", 4, 4)] {
        assert!(load_preview(&path, PreviewMode::Rendered, &cancel, GEN).is_none());
    }
}

#[test]
fn small_png_keeps_its_size() {
    let dir = tempfile::tempdir().unwrap();
    let Preview::Image {
        width,
        height,
        source_width,
        source_height,
        rgba,
        ..
    } = load(&png(&dir, "s.png", 40, 20))
    else {
        panic!("not an image");
    };
    assert_eq!(
        (width, height, source_width, source_height),
        (40, 20, 40, 20)
    );
    assert_eq!(rgba.len(), 40 * 20 * 4);
}

#[test]
fn large_png_is_downscaled_but_reports_its_source_size() {
    let dir = tempfile::tempdir().unwrap();
    let Preview::Image {
        width,
        height,
        source_width,
        source_height,
        ..
    } = load(&png(&dir, "b.png", 3000, 1500))
    else {
        panic!("not an image");
    };
    assert_eq!((source_width, source_height), (3000, 1500));
    assert_eq!(width, PREVIEW_MAX_DIM);
    assert_eq!(height, PREVIEW_MAX_DIM / 2);
}

#[test]
fn image_over_the_file_cap_is_too_large_without_reading_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge.png");
    let file = File::create(&path).unwrap();
    file.set_len(PREVIEW_IMAGE_MAX_FILE + 1).unwrap();
    assert!(
        matches!(load(&path), Preview::TooLarge { size } if size == PREVIEW_IMAGE_MAX_FILE + 1)
    );
}

#[test]
fn corrupt_png_fails() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "bad.png", b"not a png");
    assert!(matches!(load(&path), Preview::Failed(_)));
}

#[test]
fn svg_is_rasterised() {
    let dir = tempfile::tempdir().unwrap();
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"><rect width="32" height="16" fill="#f00"/></svg>"##;
    let Preview::Image { width, height, .. } = load(&write(&dir, "r.svg", svg)) else {
        panic!("not an image");
    };
    assert_eq!((width, height), (32, 16));
}

/// Run with `cargo test -p fx-app --release -- --ignored --nocapture preview_timings`.
#[test]
#[ignore = "timing report, not a correctness check"]
fn preview_timings() {
    let dir = tempfile::tempdir().unwrap();
    let small = write(&dir, "1k.txt", &vec![b'a'; 1024]);
    let large = write(&dir, "256k.txt", &vec![b'a'; PREVIEW_MAX_BYTES]);
    let photo = png(&dir, "12mp.png", 4000, 3000);
    for (label, path) in [
        ("1 KiB text", small),
        ("256 KiB text", large),
        ("12 MP png", photo),
    ] {
        let start = std::time::Instant::now();
        let preview = load(&path);
        println!(
            "{label}: {:?} ({})",
            start.elapsed(),
            matches!(preview, Preview::Text { .. } | Preview::Image { .. })
        );
    }
}

fn load_source(path: &Path) -> Preview {
    load_preview(path, PreviewMode::Source, &AtomicU64::new(GEN), GEN).expect("not cancelled")
}

#[test]
fn markdown_is_rendered_or_shown_as_source() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.md", "B.MD", "c.Markdown"] {
        let path = write(&dir, name, b"# title");
        assert!(matches!(load(&path), Preview::Markdown { .. }), "{name}");
        assert_eq!(text(load_source(&path)).0, "# title");
    }
}

#[test]
fn html_source_is_its_text() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.html", "B.HTM"] {
        let path = write(&dir, name, b"<p>x</p>");
        assert!(has_rendered_form(&path), "{name}");
        assert_eq!(text(load_source(&path)).0, "<p>x</p>");
    }
}

#[test]
fn oversized_html_is_shown_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "big.html", &vec![b'x'; 4 * 1024 * 1024 + 1]);
    let (body, truncated, _) = text(load(&path));
    assert_eq!((body.len(), truncated), (PREVIEW_MAX_BYTES, true));
}

#[test]
fn long_markdown_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "big.md", &vec![b'x'; PREVIEW_MAX_BYTES + 10]);
    assert!(matches!(
        load(&path),
        Preview::Markdown {
            truncated: true,
            ..
        }
    ));
}

#[test]
fn binary_markdown_is_binary() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "blob.md", b"ab\0cd");
    // QuickLook on macOS draws a still of any file named like Markdown.
    assert!(matches!(
        load(&path),
        Preview::Binary { size: 5 } | Preview::Poster { size: 5, .. }
    ));
}
