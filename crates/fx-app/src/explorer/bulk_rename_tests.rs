use super::Explorer;
use super::tests::{row_of, settle};
use crate::ops::NoticeKind;
use std::fs;
use std::path::{Path, PathBuf};

fn explorer_in(root: &Path) -> Explorer {
    let mut explorer = Explorer::new(root.to_path_buf(), || {});
    settle(&mut explorer);
    explorer
}

fn files(names: &[&str]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    for name in names {
        fs::write(root.join(name), name).unwrap();
    }
    (dir, root)
}

fn pair(root: &Path, from: &str, to: &str) -> (PathBuf, PathBuf) {
    (root.join(from), root.join(to))
}

fn last_notice(explorer: &mut Explorer) -> NoticeKind {
    let mut last = None;
    while let Some(notice) = explorer.take_notice() {
        last = Some(notice.kind);
    }
    last.expect("expected a notice")
}

fn selected_rows(explorer: &Explorer) -> Vec<usize> {
    let mut rows = explorer.active().selection();
    rows.sort_unstable();
    rows
}

#[test]
fn renames_in_the_background_and_selects_the_results() {
    let (_dir, root) = files(&["a1.txt", "a2.txt", "keep.txt"]);
    let mut explorer = explorer_in(&root);
    explorer.bulk_rename(vec![
        pair(&root, "a1.txt", "x1.txt"),
        pair(&root, "a2.txt", "x2.txt"),
    ]);
    settle(&mut explorer);
    assert_eq!(last_notice(&mut explorer), NoticeKind::Info);
    assert!(root.join("x1.txt").exists() && root.join("x2.txt").exists());
    assert!(!root.join("a1.txt").exists());
    let mut expected = vec![row_of(&explorer, "x1.txt"), row_of(&explorer, "x2.txt")];
    expected.sort_unstable();
    assert_eq!(selected_rows(&explorer), expected);
}

#[test]
fn a_swap_keeps_both_files() {
    let (_dir, root) = files(&["a", "b"]);
    let mut explorer = explorer_in(&root);
    explorer.bulk_rename(vec![pair(&root, "a", "b"), pair(&root, "b", "a")]);
    settle(&mut explorer);
    assert_eq!(fs::read_to_string(root.join("a")).unwrap(), "b");
    assert_eq!(fs::read_to_string(root.join("b")).unwrap(), "a");
}

#[test]
fn an_existing_target_renames_nothing() {
    let (_dir, root) = files(&["a", "b", "c"]);
    let mut explorer = explorer_in(&root);
    explorer.bulk_rename(vec![pair(&root, "a", "x"), pair(&root, "b", "c")]);
    settle(&mut explorer);
    assert_eq!(last_notice(&mut explorer), NoticeKind::Error);
    assert!(root.join("a").exists() && root.join("b").exists());
    assert!(!root.join("x").exists());
    assert_eq!(fs::read_to_string(root.join("c")).unwrap(), "c");
}

#[test]
fn an_item_and_the_folder_around_it_are_renamed_together() {
    let (_dir, root) = files(&[]);
    fs::create_dir(root.join("d")).unwrap();
    fs::write(root.join("d/f.txt"), "f").unwrap();
    let mut explorer = explorer_in(&root);
    explorer.bulk_rename(vec![
        pair(&root, "d", "e"),
        pair(&root, "d/f.txt", "d/g.txt"),
    ]);
    settle(&mut explorer);
    assert_eq!(fs::read_to_string(root.join("e/g.txt")).unwrap(), "f");
    assert_eq!(selected_rows(&explorer), [row_of(&explorer, "e")]);
}

#[test]
fn bad_requests_are_refused_before_any_job_starts() {
    let (_dir, root) = files(&["a"]);
    let mut explorer = explorer_in(&root);
    let other = tempfile::tempdir().unwrap();
    explorer.bulk_rename(vec![(root.join("a"), other.path().join("a"))]);
    assert_eq!(last_notice(&mut explorer), NoticeKind::Error);
    explorer.bulk_rename(vec![pair(&root, "a", "   ")]);
    assert_eq!(last_notice(&mut explorer), NoticeKind::Error);
    assert!(!explorer.busy());
    assert!(root.join("a").exists());
}

#[test]
fn an_empty_batch_does_nothing() {
    let (_dir, root) = files(&["a"]);
    let mut explorer = explorer_in(&root);
    explorer.bulk_rename(Vec::new());
    assert!(!explorer.busy());
    assert!(explorer.take_notice().is_none());
}
