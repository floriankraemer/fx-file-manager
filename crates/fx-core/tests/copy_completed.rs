//! The summary reports the top-level items that finished completely, with the names they really got.

use fx_core::{
    CompletedItem, Completion, ConflictPolicy, Item, Method, Op, Overrides, Request, Summary,
    TransferHandle,
};
use std::fs;
use std::path::{Path, PathBuf};

fn run(items: Vec<Item>, op: Op, policy: ConflictPolicy, overrides: Overrides) -> Summary {
    let request = Request {
        items,
        op,
        policy,
        overrides,
    };
    TransferHandle::new(|| {}).run(&request)
}

fn item(src: &Path, dst: &Path) -> Item {
    Item {
        src: src.to_path_buf(),
        dst: dst.to_path_buf(),
    }
}

fn one(src: &Path, dst: &Path, op: Op, policy: ConflictPolicy) -> Summary {
    run(vec![item(src, dst)], op, policy, Overrides::default())
}

fn forced_copy() -> Overrides {
    Overrides {
        method: Some(Method::ReadWrite),
        ..Overrides::default()
    }
}

fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir_all(src.join("tree/sub")).unwrap();
    fs::create_dir(&dst).unwrap();
    fs::write(src.join("a.txt"), b"12345").unwrap();
    fs::write(src.join("tree/sub/b"), b"b").unwrap();
    (t, src, dst)
}

fn only(s: &Summary) -> &CompletedItem {
    assert_eq!(s.completed.len(), 1, "{:?}", s.completed);
    &s.completed[0]
}

#[test]
fn a_copied_file_and_folder_are_reported_with_size_and_time() {
    let (_t, src, dst) = setup();
    let s = run(
        vec![
            item(&src.join("a.txt"), &dst.join("a.txt")),
            item(&src.join("tree"), &dst.join("tree")),
        ],
        Op::Copy,
        ConflictPolicy::Skip,
        Overrides::default(),
    );
    assert_eq!(s.completed.len(), 2);
    let file = &s.completed[0];
    assert_eq!(
        (file.src.as_path(), file.dst.as_path()),
        (src.join("a.txt").as_path(), dst.join("a.txt").as_path())
    );
    assert_eq!((file.how, file.size), (Completion::Copied, 5));
    assert!(file.mtime.is_some());
    assert_eq!(s.completed[1].dst, dst.join("tree"));
}

#[test]
fn a_conflict_rename_reports_the_name_the_copy_really_got() {
    let (_t, src, dst) = setup();
    fs::write(dst.join("a.txt"), b"old").unwrap();
    let s = one(
        &src.join("a.txt"),
        &dst.join("a.txt"),
        Op::Copy,
        ConflictPolicy::KeepBoth,
    );
    assert_eq!(only(&s).dst, dst.join("a (2).txt"));
    assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"old");
    fs::write(dst.join("tree"), b"a file in the way").unwrap();
    let s = one(
        &src.join("tree"),
        &dst.join("tree"),
        Op::Copy,
        ConflictPolicy::KeepBoth,
    );
    assert_eq!(only(&s).dst, dst.join("tree (2)"));
}

#[test]
fn overwritten_and_merged_items_are_not_reported() {
    let (_t, src, dst) = setup();
    fs::write(dst.join("a.txt"), b"old").unwrap();
    fs::create_dir_all(dst.join("tree")).unwrap();
    let s = run(
        vec![
            item(&src.join("a.txt"), &dst.join("a.txt")),
            item(&src.join("tree"), &dst.join("tree")),
        ],
        Op::Copy,
        ConflictPolicy::Overwrite,
        Overrides::default(),
    );
    assert!(s.completed.is_empty(), "{:?}", s.completed);
}

#[test]
fn only_the_items_that_finished_are_reported() {
    let (_t, src, dst) = setup();
    let s = run(
        vec![
            item(&src.join("missing"), &dst.join("missing")),
            item(&src.join("a.txt"), &dst.join("a.txt")),
        ],
        Op::Copy,
        ConflictPolicy::Skip,
        Overrides::default(),
    );
    assert_eq!(s.error_count(), 1);
    assert_eq!(only(&s).src, src.join("a.txt"));
}

#[test]
fn a_cancelled_copy_reports_nothing() {
    let (_t, src, dst) = setup();
    let handle = TransferHandle::new(|| {});
    handle.cancel();
    let request = Request::into_dir(
        &[src.join("a.txt"), src.join("tree")],
        &dst,
        Op::Copy,
        ConflictPolicy::Skip,
    );
    let s = handle.run(&request);
    assert!(s.cancelled);
    assert!(s.completed.is_empty(), "{:?}", s.completed);
}

#[test]
fn a_rename_move_reports_the_rename_and_a_kept_name() {
    let (_t, src, dst) = setup();
    fs::write(dst.join("a.txt"), b"old").unwrap();
    let s = one(
        &src.join("a.txt"),
        &dst.join("a.txt"),
        Op::Move,
        ConflictPolicy::KeepBoth,
    );
    let moved = only(&s);
    assert_eq!(
        (moved.how, moved.dst.as_path()),
        (Completion::Renamed, dst.join("a (2).txt").as_path())
    );
    let s = one(
        &src.join("tree"),
        &dst.join("tree"),
        Op::Move,
        ConflictPolicy::Skip,
    );
    assert_eq!(only(&s).dst, dst.join("tree"));
}

#[test]
fn a_move_by_copying_reports_it_once_the_source_is_gone() {
    let (_t, src, dst) = setup();
    let s = run(
        vec![item(&src.join("a.txt"), &dst.join("a.txt"))],
        Op::Move,
        ConflictPolicy::Skip,
        forced_copy(),
    );
    assert_eq!(
        (only(&s).how, only(&s).size),
        (Completion::CopiedAndRemoved, 5)
    );
    assert!(!src.join("a.txt").exists());
}

#[test]
fn a_merge_or_overwrite_by_move_is_not_reported() {
    let (_t, src, dst) = setup();
    fs::create_dir_all(dst.join("tree")).unwrap();
    fs::write(dst.join("a.txt"), b"old").unwrap();
    let s = run(
        vec![
            item(&src.join("a.txt"), &dst.join("a.txt")),
            item(&src.join("tree"), &dst.join("tree")),
        ],
        Op::Move,
        ConflictPolicy::Overwrite,
        Overrides::default(),
    );
    assert!(s.completed.is_empty(), "{:?}", s.completed);
}
