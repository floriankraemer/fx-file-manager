use super::*;
use std::collections::BTreeSet;

fn touch(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name);
    fs::write(&path, name).unwrap();
    path
}

fn pair(root: &Path, from: &str, to: &str) -> (PathBuf, PathBuf) {
    (root.join(from), root.join(to))
}

fn names(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

fn set(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn a_swap_exchanges_both_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "a");
    touch(root, "b");
    let outcome = bulk_rename(&[pair(root, "a", "b"), pair(root, "b", "a")]);
    assert_eq!(outcome.notice.kind, NoticeKind::Info);
    assert_eq!(text(&root.join("a")), "b");
    assert_eq!(text(&root.join("b")), "a");
    assert_eq!(names(root), set(&["a", "b"]));
}

#[test]
fn a_shift_chain_loses_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in ["1", "2", "3"] {
        touch(root, name);
    }
    let renames = [
        pair(root, "1", "2"),
        pair(root, "2", "3"),
        pair(root, "3", "4"),
    ];
    assert_eq!(bulk_rename(&renames).notice.kind, NoticeKind::Info);
    assert_eq!(names(root), set(&["2", "3", "4"]));
    assert_eq!(text(&root.join("4")), "3");
    assert_eq!(text(&root.join("2")), "1");
}

#[test]
fn a_folder_and_an_item_inside_it_are_renamed_together() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("d")).unwrap();
    touch(&root.join("d"), "f.txt");
    let renames = [pair(root, "d", "e"), pair(root, "d/f.txt", "d/g.txt")];
    let outcome = bulk_rename(&renames);
    assert_eq!(outcome.notice.kind, NoticeKind::Info);
    assert_eq!(names(root), set(&["e"]));
    assert_eq!(names(&root.join("e")), set(&["g.txt"]));
}

#[test]
fn success_selects_every_target() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "a");
    let outcome = bulk_rename(&[pair(root, "a", "b")]);
    assert_eq!(outcome.selected, [root.join("b")]);
    assert_eq!(outcome.touched, [root.to_path_buf()]);
}

#[test]
fn an_existing_target_refuses_the_whole_batch() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in ["a", "b", "c"] {
        touch(root, name);
    }
    let outcome = bulk_rename(&[pair(root, "a", "x"), pair(root, "b", "c")]);
    assert_eq!(outcome.notice.kind, NoticeKind::Error);
    assert!(outcome.selected.is_empty());
    assert_eq!(names(root), set(&["a", "b", "c"]));
    assert_eq!(text(&root.join("c")), "c");
}

#[cfg(unix)]
#[test]
fn a_dangling_symlink_counts_as_an_existing_target() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "a");
    std::os::unix::fs::symlink(root.join("nowhere"), root.join("x")).unwrap();
    let outcome = bulk_rename(&[pair(root, "a", "x")]);
    assert_eq!(outcome.notice.kind, NoticeKind::Error);
    assert_eq!(names(root), set(&["a", "x"]));
}

#[test]
fn a_failure_half_way_rolls_the_finished_steps_back() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "a");
    touch(root, "b");
    let renames = [
        pair(root, "a", "x"),
        pair(root, "b", "y"),
        pair(root, "ghost", "z"),
    ];
    let outcome = bulk_rename(&renames);
    assert_eq!(outcome.notice.kind, NoticeKind::Error);
    assert!(outcome.selected.is_empty());
    assert_eq!(names(root), set(&["a", "b"]));
    assert_eq!(text(&root.join("a")), "a");
}

#[test]
fn a_failure_in_a_cycle_restores_the_original_names() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "a");
    touch(root, "b");
    let renames = [
        pair(root, "a", "b"),
        pair(root, "b", "a"),
        pair(root, "ghost", "z"),
    ];
    let outcome = bulk_rename(&renames);
    assert_eq!(outcome.notice.kind, NoticeKind::Error);
    assert_eq!(names(root), set(&["a", "b"]));
    assert_eq!(text(&root.join("a")), "a");
    assert_eq!(text(&root.join("b")), "b");
}

#[test]
fn a_failure_on_the_first_step_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = bulk_rename(&[pair(dir.path(), "ghost", "z")]);
    assert_eq!(outcome.notice.kind, NoticeKind::Error);
    assert!(names(dir.path()).is_empty());
}

#[test]
fn a_case_only_rename_changes_the_case() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "a.txt");
    let outcome = bulk_rename(&[pair(root, "a.txt", "A.txt")]);
    assert_eq!(outcome.notice.kind, NoticeKind::Info);
    assert_eq!(names(root), set(&["A.txt"]));
    assert_eq!(text(&root.join("A.txt")), "a.txt");
}

#[test]
fn a_case_only_swap_next_to_other_renames_works() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "a");
    touch(root, "b");
    let renames = [pair(root, "a", "A"), pair(root, "b", "c")];
    assert_eq!(bulk_rename(&renames).notice.kind, NoticeKind::Info);
    assert_eq!(names(root), set(&["A", "c"]));
}

#[test]
fn a_single_rename_never_replaces_an_entry() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    touch(root, "a");
    touch(root, "b");
    let outcome = rename(&root.join("a"), &root.join("b"));
    assert_eq!(outcome.notice.kind, NoticeKind::Error);
    assert_eq!(text(&root.join("b")), "b");
    assert_eq!(
        rename(&root.join("a"), &root.join("c")).notice.kind,
        NoticeKind::Info
    );
    assert_eq!(names(root), set(&["b", "c"]));
}
