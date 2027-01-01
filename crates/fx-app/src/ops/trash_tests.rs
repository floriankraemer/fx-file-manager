use super::replay::apply;
use super::trashing::trash_local;
use super::{NoticeKind, Outcome};
use crate::recycle::fake::FakeTrash;
use crate::recycle::{TrashRef, resolve};
use crate::undo::{Created, Direction, UndoEntry};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    trash: FakeTrash,
}

fn fixture(names: &[&str]) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fs::create_dir(root.join("bin")).unwrap();
    for name in names {
        fs::write(root.join(name), name).unwrap();
    }
    let trash = FakeTrash::new(&root.join("bin"));
    Fixture {
        _dir: dir,
        root,
        trash,
    }
}

impl Fixture {
    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn trash(&self, names: &[&str]) -> Outcome {
        let paths: Vec<PathBuf> = names.iter().map(|name| self.path(name)).collect();
        trash_local(&paths, &self.trash)
    }

    fn replay(&self, outcome: &Outcome, direction: Direction) -> Outcome {
        apply(
            outcome.undo.as_ref().expect("an entry"),
            direction,
            &self.trash,
        )
    }
}

#[test]
fn trashed_items_come_back_on_undo_and_go_again_on_redo() {
    let fx = fixture(&["a", "b"]);
    let trashed = fx.trash(&["a", "b"]);
    assert!(!fx.path("a").exists() && !fx.path("b").exists());

    let undone = fx.replay(&trashed, Direction::Undo);
    assert_eq!(undone.notice.kind, NoticeKind::Info);
    assert_eq!(undone.notice.text, "Undid: Move 2 items to trash");
    assert_eq!(fs::read(fx.path("a")).unwrap(), b"a");
    assert!(fx.path("b").exists());

    let redone = fx.replay(&undone, Direction::Redo);
    assert_eq!(redone.notice.text, "Redid: Move 2 items to trash");
    assert!(!fx.path("a").exists() && !fx.path("b").exists());

    fx.replay(&redone, Direction::Undo);
    assert!(fx.path("a").exists() && fx.path("b").exists());
}

#[test]
fn undo_never_replaces_what_now_occupies_the_path() {
    let fx = fixture(&["a"]);
    let trashed = fx.trash(&["a"]);
    fs::write(fx.path("a"), "newer").unwrap();

    let undone = fx.replay(&trashed, Direction::Undo);
    assert_eq!(undone.notice.kind, NoticeKind::Error);
    assert!(undone.undo.is_none());
    assert_eq!(fs::read(fx.path("a")).unwrap(), b"newer");
    assert_eq!(fx.trash.len(), 1);
}

#[test]
fn a_partly_failed_batch_restores_what_it_can_and_reports_the_rest() {
    let fx = fixture(&["a", "b"]);
    let trashed = fx.trash(&["a", "b"]);
    fs::write(fx.path("a"), "newer").unwrap();

    let undone = fx.replay(&trashed, Direction::Undo);
    assert_eq!(undone.notice.kind, NoticeKind::Error);
    assert!(
        undone
            .notice
            .text
            .starts_with("Undid 1 of 2 for Move 2 items to trash")
    );
    assert_eq!(fs::read(fx.path("b")).unwrap(), b"b");
    assert!(matches!(&undone.undo, Some(UndoEntry::Restored { items }) if items.len() == 1));
}

#[test]
fn items_that_cannot_be_told_apart_leave_no_undo_entry() {
    let fx = fixture(&["a"]);
    fx.trash(&["a"]);
    fs::write(fx.path("a"), "again").unwrap();

    let second = fx.trash(&["a"]);
    assert!(second.undo.is_none());
    assert!(second.notice.text.starts_with("Moved 1 item to trash"));
    assert!(second.notice.text.contains("cannot be undone"));
    assert_eq!(fx.trash.len(), 2);
}

#[test]
fn the_same_path_trashed_in_different_seconds_is_told_apart() {
    let fx = fixture(&["a"]);
    fx.trash(&["a"]);
    fx.trash.tick();
    fs::write(fx.path("a"), "again").unwrap();

    let second = fx.trash(&["a"]);
    let undone = fx.replay(&second, Direction::Undo);
    assert_eq!(fs::read(fx.path("a")).unwrap(), b"again");
    assert_eq!(undone.notice.kind, NoticeKind::Info);
}

fn copied(fx: &Fixture, name: &str) -> UndoEntry {
    UndoEntry::Copied {
        created: vec![Created::of(&fx.path(name)).unwrap()],
    }
}

#[test]
fn undoing_a_copy_trashes_it_and_redo_restores_it() {
    let fx = fixture(&["copy"]);
    let entry = copied(&fx, "copy");

    let undone = apply(&entry, Direction::Undo, &fx.trash);
    assert_eq!(undone.notice.text, "Undid: Copy copy");
    assert!(!fx.path("copy").exists());

    let redone = fx.replay(&undone, Direction::Redo);
    assert_eq!(redone.notice.text, "Redid: Copy copy");
    assert!(fx.path("copy").exists());
    assert!(matches!(redone.undo, Some(UndoEntry::Copied { .. })));
}

#[test]
fn a_copy_that_was_edited_is_refused() {
    let fx = fixture(&["copy"]);
    let entry = copied(&fx, "copy");
    fs::write(fx.path("copy"), "edited and longer").unwrap();

    let undone = apply(&entry, Direction::Undo, &fx.trash);
    assert_eq!(undone.notice.kind, NoticeKind::Error);
    assert!(undone.notice.text.contains("changed after it was created"));
    assert!(undone.undo.is_none());
    assert!(fx.path("copy").exists());
    assert_eq!(fx.trash.len(), 0);
}

#[test]
fn redo_only_trashes_the_item_it_restored() {
    let fx = fixture(&["a"]);
    let trashed = fx.trash(&["a"]);
    let undone = fx.replay(&trashed, Direction::Undo);
    fs::write(fx.path("a"), "replaced by something else").unwrap();

    let redone = fx.replay(&undone, Direction::Redo);
    assert_eq!(redone.notice.kind, NoticeKind::Error);
    assert_eq!(
        fs::read(fx.path("a")).unwrap(),
        b"replaced by something else"
    );
    assert_eq!(fx.trash.len(), 0);
}

#[test]
fn resolving_a_ten_thousand_item_trash_is_fast() {
    const COUNT: usize = 10_000;
    let paths: Vec<PathBuf> = (0..COUNT)
        .map(|n| PathBuf::from(format!("/data/f{n}")))
        .collect();
    let listing: Vec<TrashRef> = paths
        .iter()
        .map(|path| TrashRef {
            original: path.clone(),
            id: OsString::from(path),
            deleted_at: 5,
        })
        .collect();

    let resolve_once = || {
        let listing = listing.clone();
        let started = Instant::now();
        assert_eq!(resolve(&paths, listing, 0).len(), COUNT);
        started.elapsed()
    };
    // Other programs can slow down one run, but not the fastest of many.
    let fastest = (0..20).map(|_| resolve_once()).min().unwrap();
    assert!(fastest < Duration::from_millis(100), "took {fastest:?}");
}

#[test]
fn resolution_ignores_items_older_than_the_batch() {
    let item = |at| TrashRef {
        original: Path::new("/a").to_path_buf(),
        id: OsString::from(format!("id{at}")),
        deleted_at: at,
    };
    let paths = [PathBuf::from("/a")];
    let resolved = resolve(&paths, vec![item(5), item(9), item(1)], 4);
    assert_eq!(resolved, vec![crate::recycle::Trashed::Found(item(9))]);
}
