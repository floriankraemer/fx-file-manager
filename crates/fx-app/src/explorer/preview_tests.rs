use super::Explorer;
use super::tests::{row_of, settle, wait_for};
use crate::preview::{Preview, PreviewContent};
use std::fs;

fn fixture() -> (tempfile::TempDir, Explorer) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), "alpha").unwrap();
    fs::write(dir.path().join("b.txt"), "beta").unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();
    let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
    settle(&mut explorer);
    (dir, explorer)
}

fn select(explorer: &mut Explorer, name: &str) {
    let row = row_of(explorer, name);
    explorer.active_mut().select(Some(row));
    explorer.request_preview();
}

#[test]
fn selecting_a_file_yields_a_ready_preview() {
    let (dir, mut explorer) = fixture();
    select(&mut explorer, "a.txt");
    assert!(matches!(
        explorer.preview_content(),
        PreviewContent::Loading
    ));
    wait_for(&mut explorer, "preview", |e| {
        matches!(e.preview_content(), PreviewContent::Ready(_))
    });
    let PreviewContent::Ready(preview) = explorer.preview_content() else {
        unreachable!();
    };
    assert!(matches!(&**preview, Preview::Text { text, .. } if text == "alpha"));
    assert_eq!(
        explorer.preview_path(),
        Some(dir.path().join("a.txt").as_path())
    );
}

#[test]
fn a_folder_has_no_preview() {
    let (_dir, mut explorer) = fixture();
    select(&mut explorer, "sub");
    assert!(matches!(explorer.preview_content(), PreviewContent::Empty));
}

#[test]
fn multi_selection_clears_the_preview() {
    let (_dir, mut explorer) = fixture();
    select(&mut explorer, "a.txt");
    explorer.active_mut().select_all();
    explorer.request_preview();
    assert!(matches!(explorer.preview_content(), PreviewContent::Empty));
    assert!(explorer.preview_path().is_none());
}
