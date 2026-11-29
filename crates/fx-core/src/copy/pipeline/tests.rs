//! Steps that a whole transfer cannot reach deterministically: the move's verification of a tree that
//! changed after it was copied, grouping, identity checks and the space warnings.

use super::preflight::{self, Parents, Top};
use super::*;
use crate::EntryKind;
use crate::copy::{Item, Overrides, Time};
use crate::sys::volume_info;
use std::fs;
use std::time::{Duration, SystemTime};

/// Runs `f` on the job of a cross-volume style move inside `dir`.
pub(super) fn with_move_job(dir: &Path, f: impl FnOnce(&mut Job<'_>)) {
    let sh = Shared::new(Box::new(|| {}));
    let items: Vec<Arc<ItemState>> = vec![Arc::default()];
    let vol = volume_info(dir);
    let plan = CopyPlan::for_moved_data_on(Os::CURRENT, &vol, &vol, 4);
    let req = request(Vec::new(), Op::Move);
    f(&mut Job::new(&sh, &req, &items, plan, (&vol, &vol), true));
}

fn request(items: Vec<Item>, op: Op) -> Request {
    Request {
        items,
        op,
        policy: ConflictPolicy::Skip,
        overrides: Overrides::default(),
    }
}

fn top(src: &Path, dst: &Path) -> Top {
    let req = request(Vec::new(), Op::Copy);
    preflight::prepare(&req, 0, src, dst, 4, &mut Parents::default())
        .unwrap()
        .unwrap()
}

fn write(path: &Path, data: &[u8], mtime_secs: u64) {
    fs::write(path, data).unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(mtime_secs))
        .unwrap();
}

/// Whether the move would delete `src`, given `dst` as its copy, with a 2 s mtime step as on FAT.
fn removes(src: &Path, dst: &Path) -> bool {
    let mut removed = false;
    with_move_job(src.parent().unwrap(), |job| {
        job.caps.mtime_granularity_ns = 2_000_000_000;
        removed = job.remove_verified(0, src, dst);
    });
    assert_eq!(removed, fs::symlink_metadata(src).is_err());
    removed
}

#[test]
fn a_source_file_is_removed_only_while_its_copy_matches() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    write(&src, b"data", 1000);

    write(&dst, b"dat", 1000);
    assert!(!removes(&src, &dst), "another size");
    write(&dst, b"data", 1002);
    assert!(!removes(&src, &dst), "a time one step apart");
    fs::remove_file(&dst).unwrap();
    assert!(!removes(&src, &dst), "no copy");
    write(&dst, b"data", 1001);
    assert!(removes(&src, &dst), "a time within one step");
}

#[test]
fn a_source_is_never_removed_for_a_copy_of_another_kind_or_itself() {
    let t = tempfile::tempdir().unwrap();
    let (dir, file) = (t.path().join("dir"), t.path().join("file"));
    fs::create_dir(&dir).unwrap();
    write(&file, b"x", 1000);
    assert!(!removes(&dir, &file), "an empty folder against a file");
    // Windows reports no inode; `prepare` compares canonical paths there instead.
    #[cfg(unix)]
    assert!(!removes(&file, &file), "the source is its own copy");
}

#[cfg(unix)]
#[test]
fn a_source_with_a_second_name_as_its_copy_stays() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    write(&src, b"x", 1000);
    fs::hard_link(&src, &dst).unwrap();
    assert!(!removes(&src, &dst));
}

#[cfg(unix)]
#[test]
fn a_source_link_is_removed_only_if_the_copy_points_to_the_same_target() {
    use std::os::unix::fs::symlink;
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    symlink("one", &src).unwrap();
    symlink("two", &dst).unwrap();
    assert!(!removes(&src, &dst));
    fs::remove_file(&dst).unwrap();
    symlink("one", &dst).unwrap();
    assert!(removes(&src, &dst));
}

#[test]
fn entries_that_appeared_after_the_copy_stay_with_their_folder() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    for dir in [&src, &dst] {
        fs::create_dir(dir).unwrap();
        write(&dir.join("copied"), b"x", 1000);
    }
    write(&src.join("late"), b"late", 1000);
    assert!(!removes(&src, &dst));
    assert!(src.join("late").is_file());
    assert!(!src.join("copied").exists());
}

#[test]
fn a_cancel_ends_a_merge() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    write(&src.join("a"), b"a", 1000);
    with_move_job(t.path(), |job| {
        job.sh.cancel();
        let e = job.merge_dirs(0, &src, &dst).unwrap_err();
        assert!(is_cancelled(&e));
    });
    assert!(src.join("a").is_file());
}

/// Bind mounts and subvolumes report one volume but refuse the rename: the item must be copied.
#[cfg(target_os = "linux")]
#[test]
fn a_rename_across_devices_turns_into_a_copying_move() {
    use std::os::unix::fs::MetadataExt;
    let near = tempfile::tempdir().unwrap();
    let Ok(far) = tempfile::tempdir_in("/dev/shm") else {
        return;
    };
    let device = |p: &Path| fs::metadata(p).unwrap().dev();
    if device(near.path()) == device(far.path()) {
        return;
    }
    let (src, dst) = (near.path().join("a"), far.path().join("a"));
    write(&src, b"a", 1000);
    let mut renaming = top(&src, &dst);
    let vol = renaming.src_vol;
    renaming.plan = CopyPlan::for_pair(&vol, &vol, Op::Move, 4);
    assert!(renaming.plan.renames());

    let sh = Shared::new(Box::new(|| {}));
    let items: Vec<Arc<ItemState>> = vec![Arc::default()];
    let req = request(Vec::new(), Op::Move);
    let copies = rename_same_volume(&req, &sh, &items, vec![renaming], 4);

    assert_eq!(copies.len(), 1);
    assert!(!copies[0].plan.renames());
    assert_eq!(copies[0].plan.durability, Durability::BeforeSourceDelete);
    assert!(sh.report().is_empty() && src.is_file());
}

#[test]
fn items_share_a_job_only_with_the_same_volumes_and_plan() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("a");
    write(&src, b"a", 1000);
    let item = || {
        let mut top = top(&src, &t.path().join("b"));
        (top.src_vol.id, top.dst_vol.id) = (Some(1), Some(1));
        top
    };
    let (mut from, mut to, mut planned) = (item(), item(), item());
    from.src_vol.id = Some(2);
    to.dst_vol.id = Some(2);
    planned.plan.workers += 1;
    let groups = group_by_plan(vec![item(), from, to, planned, item()]);
    let sizes: Vec<usize> = groups.iter().map(|g| g.tops.len()).collect();
    assert_eq!(sizes, [2, 1, 1, 1]);
}

#[test]
fn only_a_known_inode_on_the_same_device_is_the_same_file() {
    let meta = |dev, ino| Meta {
        dev,
        ino,
        ..Meta::default()
    };
    assert!(same_inode(&meta(1, 7), &meta(1, 7)));
    assert!(!same_inode(&meta(1, 7), &meta(2, 7)));
    assert!(!same_inode(&meta(1, 7), &meta(1, 8)));
    // Windows reports no inode: nothing may be treated as identical.
    assert!(!same_inode(&meta(1, 0), &meta(1, 0)));
}

#[test]
fn a_folder_is_inside_itself_by_path_or_by_identity() {
    let t = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(t.path()).unwrap();
    // No inode, as on Windows: the path alone decides.
    let unknown = Meta::default();
    assert!(preflight::is_inside(&root, &root.join("x"), &unknown));
    assert!(!preflight::is_inside(
        &root.join("y"),
        &root.join("x"),
        &unknown
    ));
    // A bind mount hides the nesting from paths; the ancestor's inode gives it away.
    #[cfg(unix)]
    {
        let meta = os::lstat(&root).unwrap();
        let elsewhere = Path::new("/nonexistent");
        assert!(preflight::is_inside(elsewhere, &root.join("x"), &meta));
    }
}

#[test]
fn only_dense_files_have_a_size_known_before_the_walk() {
    let meta = |sparse| Meta {
        size: 10,
        sparse,
        mtime: Time::default(),
        ..Meta::default()
    };
    assert_eq!(preflight::known_bytes(EntryKind::File, &meta(false)), 10);
    assert_eq!(preflight::known_bytes(EntryKind::File, &meta(true)), 0);
    assert_eq!(preflight::known_bytes(EntryKind::Dir, &meta(false)), 0);
}

/// The number of space warnings `check` records.
fn space_warnings(dir: &Path, check: impl FnOnce(&Job<'_>)) -> usize {
    let mut count = 0;
    with_move_job(dir, |job| {
        check(job);
        let report = job.sh.report();
        assert!(report.iter().all(|e| e.warning));
        count = report.len();
    });
    count
}

#[test]
fn a_shortfall_is_warned_per_destination_for_the_sum_of_its_files() {
    let t = tempfile::tempdir().unwrap();
    let (src, other) = (t.path().join("a"), t.path().join("other"));
    write(&src, b"a", 1000);
    fs::create_dir(&other).unwrap();
    let Some(free) = os::free_space(t.path()) else {
        return;
    };
    // Each fits on its own, both together do not.
    let sized = |dst: &Path| Top {
        known_bytes: free / 4 * 3,
        ..top(&src, dst)
    };
    let together = [sized(&t.path().join("b")), sized(&t.path().join("c"))];
    let apart = [sized(&t.path().join("b")), sized(&other.join("c"))];
    let warned = |tops: &[Top]| space_warnings(t.path(), |job| job.early_space_check(tops));
    assert_eq!(warned(&together), 1);
    assert_eq!(warned(&apart), 0);
    // Sizes on one destination are added up, not multiplied.
    let small = |dst: &str| Top {
        known_bytes: 1 << 28,
        ..top(&src, &t.path().join(dst))
    };
    assert_eq!(warned(&[small("d"), small("e")]), 0);
}

#[test]
fn the_walked_total_is_checked_against_free_space() {
    let t = tempfile::tempdir().unwrap();
    if os::free_space(t.path()).is_none() {
        return;
    }
    let warned = space_warnings(t.path(), |job| {
        Progress::add(&job.sh.progress.bytes_total, u64::MAX);
        job.check_space(t.path());
    });
    assert_eq!(warned, 1);
}

/// Linux flushes once at the barrier; elsewhere a move must fsync each file before deleting sources.
#[test]
fn only_a_copying_move_off_linux_syncs_each_file() {
    let t = tempfile::tempdir().unwrap();
    with_move_job(t.path(), |job| {
        assert_eq!(job.ctx().durable, Os::CURRENT != Os::Linux);
        job.plan.durability = Durability::None;
        assert!(!job.ctx().durable);
    });
}
