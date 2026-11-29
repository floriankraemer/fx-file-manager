//! Moves, merges and what a watcher sees of a transfer's progress.

use fx_core::{
    ConflictPolicy, Item, Method, Op, Order, Overrides, Request, Schedule, Summary, TransferHandle,
};
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

fn request(src: &Path, dst: &Path, op: Op, policy: ConflictPolicy, o: Overrides) -> Request {
    Request {
        items: vec![Item {
            src: src.to_path_buf(),
            dst: dst.to_path_buf(),
        }],
        op,
        policy,
        overrides: o,
    }
}

fn two_phase() -> Schedule {
    Schedule::TwoPhase {
        order: Order::Extent,
    }
}

fn scheduled(schedule: Schedule) -> Overrides {
    Overrides {
        schedule: Some(schedule),
        ..Overrides::default()
    }
}

/// Links are not copied bytes: counting their length would leave a finished transfer short of its total.
#[cfg(unix)]
#[test]
fn finished_totals_match_what_was_copied() {
    for schedule in [Schedule::Streaming, two_phase()] {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("src");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a"), b"12345").unwrap();
        fs::write(src.join("sub/b"), b"123").unwrap();
        std::os::unix::fs::symlink("a", src.join("link")).unwrap();
        let handle = TransferHandle::new(|| {});
        handle.run(&request(
            &src,
            &t.path().join("dst"),
            Op::Copy,
            ConflictPolicy::Skip,
            scheduled(schedule),
        ));
        let end = handle.snapshot();
        assert_eq!((end.files_total, end.files_done), (3, 3), "{schedule:?}");
        assert_eq!((end.bytes_total, end.bytes_done), (8, 8), "{schedule:?}");
        assert!(end.bytes_complete, "{schedule:?}");
    }
}

fn run(req: &Request) -> Summary {
    TransferHandle::new(|| {}).run(req)
}

fn move_with(src: &Path, dst: &Path, policy: ConflictPolicy) -> Summary {
    run(&request(src, dst, Op::Move, policy, Overrides::default()))
}

/// A forced method skips the rename, so the move copies and then deletes as across volumes.
fn copied() -> Overrides {
    Overrides {
        method: Some(Method::ReadWrite),
        ..Overrides::default()
    }
}

#[test]
fn a_renamed_item_counts_as_done() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("a"), t.path().join("b"));
    fs::write(&src, b"a").unwrap();
    let s = move_with(&src, &dst, ConflictPolicy::Skip);
    assert_eq!((s.files, s.items_done, s.error_count()), (1, 1, 0));
}

#[test]
fn a_rename_move_onto_a_file_follows_the_policy() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("a.txt"), t.path().join("b.txt"));
    fs::write(&src, b"new").unwrap();
    fs::write(&dst, b"old").unwrap();

    let s = move_with(&src, &dst, ConflictPolicy::KeepBoth);
    assert_eq!(s.error_count(), 0, "{:?}", s.errors);
    assert!(!src.exists());
    assert_eq!(fs::read(&dst).unwrap(), b"old");
    assert_eq!(fs::read(t.path().join("b (2).txt")).unwrap(), b"new");

    fs::write(&src, b"newer").unwrap();
    let s = move_with(&src, &dst, ConflictPolicy::Overwrite);
    assert_eq!(s.error_count(), 0, "{:?}", s.errors);
    assert!(!src.exists());
    assert_eq!(fs::read(&dst).unwrap(), b"newer");
}

#[test]
fn a_rename_move_never_replaces_an_item_of_another_kind() {
    let t = tempfile::tempdir().unwrap();
    let (file, dir) = (t.path().join("file"), t.path().join("dir"));
    fs::write(&file, b"file").unwrap();
    fs::create_dir(&dir).unwrap();
    for (src, dst) in [(&file, &dir), (&dir, &file)] {
        let s = move_with(src, dst, ConflictPolicy::Overwrite);
        assert_eq!((s.error_count(), s.items_done), (1, 0), "{:?}", s.errors);
        assert_eq!(s.errors[0].kind, std::io::ErrorKind::AlreadyExists);

        let s = move_with(src, dst, ConflictPolicy::Skip);
        assert_eq!((s.error_count(), s.skipped, s.items_done), (0, 1, 0));
        assert!(file.is_file() && dir.is_dir());
    }
}

#[test]
fn a_merge_moves_everything_it_can_past_failing_entries() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    for i in 0..3 {
        fs::write(src.join(format!("clash{i}")), b"file").unwrap();
        fs::create_dir(dst.join(format!("clash{i}"))).unwrap();
        fs::write(src.join(format!("fine{i}")), b"fine").unwrap();
    }
    let s = move_with(&src, &dst, ConflictPolicy::Overwrite);
    assert_eq!((s.error_count(), s.items_done), (3, 0), "{:?}", s.errors);
    for i in 0..3 {
        assert!(src.join(format!("clash{i}")).is_file());
        assert_eq!(fs::read(dst.join(format!("fine{i}"))).unwrap(), b"fine");
    }
}

#[test]
fn items_with_skips_are_not_done() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("a"), t.path().join("b"));
    fs::write(&src, b"a").unwrap();
    fs::write(&dst, b"b").unwrap();
    let mut req = request(&src, &dst, Op::Copy, ConflictPolicy::Skip, copied());
    req.items.push(Item {
        src: t.path().join("missing"),
        dst: t.path().join("c"),
    });
    req.items.push(Item {
        src: src.clone(),
        dst: t.path().join("d"),
    });
    let s = run(&req);
    assert_eq!((s.items, s.items_done), (3, 1));
}

/// Starts a transfer that blocks on its first conflict, and checks `walk_complete` there.
fn walk_complete_at_conflict(req: Request, expected: bool) {
    let handle = TransferHandle::new(|| {});
    let worker = {
        let handle = handle.clone();
        thread::spawn(move || handle.run(&req))
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    let settled =
        || !handle.conflicts().is_empty() && (!expected || handle.snapshot().walk_complete);
    while !settled() && Instant::now() < deadline {
        thread::yield_now();
    }
    let seen = handle.snapshot().walk_complete;
    handle.cancel();
    worker.join().unwrap();
    assert_eq!(seen, expected);
}

#[test]
fn totals_are_final_once_the_walk_is_over_while_files_still_copy() {
    for schedule in [Schedule::Streaming, two_phase()] {
        let t = tempfile::tempdir().unwrap();
        let (src, dst) = (t.path().join("src"), t.path().join("dst"));
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::create_dir_all(dst.join("sub")).unwrap();
        fs::write(src.join("sub/f"), b"new").unwrap();
        fs::write(dst.join("sub/f"), b"old").unwrap();
        let o = scheduled(schedule);
        walk_complete_at_conflict(request(&src, &dst, Op::Copy, ConflictPolicy::Ask, o), true);
    }
}

#[test]
fn totals_are_not_final_while_a_folder_is_still_unlisted() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::create_dir(&dst).unwrap();
    // A file in the way of the folder blocks its visit on the conflict.
    fs::write(dst.join("sub"), b"file").unwrap();
    let o = Overrides {
        workers: Some(1),
        ..scheduled(Schedule::Streaming)
    };
    walk_complete_at_conflict(request(&src, &dst, Op::Copy, ConflictPolicy::Ask, o), false);
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn a_copied_move_removes_links_and_never_follows_them() {
        let t = tempfile::tempdir().unwrap();
        let (src, dst) = (t.path().join("src"), t.path().join("dst"));
        let outside = t.path().join("outside");
        fs::create_dir(&src).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("keep"), b"keep").unwrap();
        symlink(&outside, src.join("to_dir")).unwrap();
        symlink(outside.join("keep"), src.join("to_file")).unwrap();
        symlink("nowhere", src.join("dangling")).unwrap();
        let s = run(&request(
            &src,
            &dst,
            Op::Move,
            ConflictPolicy::Skip,
            copied(),
        ));
        assert_eq!(s.error_count(), 0, "{:?}", s.errors);
        assert!(s.kept_sources.is_empty(), "{:?}", s.kept_sources);
        assert!(!src.exists());
        assert_eq!(fs::read_link(dst.join("to_dir")).unwrap(), outside);
        assert_eq!(fs::read(outside.join("keep")).unwrap(), b"keep");
    }

    #[test]
    fn a_failed_rename_reports_its_own_error() {
        if rustix::process::geteuid().is_root() {
            return; // root renames out of a read-only folder.
        }
        let t = tempfile::tempdir().unwrap();
        let locked = t.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("a"), b"a").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        let s = move_with(&locked.join("a"), &t.path().join("b"), ConflictPolicy::Skip);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!((s.error_count(), s.items_done), (1, 0));
        assert_eq!(s.errors[0].kind, std::io::ErrorKind::PermissionDenied);
    }

    /// Two names of one file: a move has nothing to do, a copy lands beside it.
    #[test]
    fn a_hardlink_of_the_source_is_the_source() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        fs::write(&a, b"x").unwrap();
        fs::hard_link(&a, &b).unwrap();
        let s = move_with(&a, &b, ConflictPolicy::Overwrite);
        assert_eq!((s.items_done, s.skipped, s.error_count()), (1, 0, 0));
        assert!(a.exists() && b.exists());

        let s = run(&request(
            &a,
            &b,
            Op::Copy,
            ConflictPolicy::Overwrite,
            Overrides::default(),
        ));
        assert_eq!(s.error_count(), 0, "{:?}", s.errors);
        assert_eq!(fs::read(t.path().join("b copy (1)")).unwrap(), b"x");
    }
}
