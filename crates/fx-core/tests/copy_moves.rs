//! Moves, merges and what a watcher sees of a transfer's progress.

use fx_core::{
    ConflictPolicy, Item, Method, Op, Order, Overrides, Request, Schedule, Summary, TransferHandle,
};
use std::fs;
use std::path::Path;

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
    }
}
