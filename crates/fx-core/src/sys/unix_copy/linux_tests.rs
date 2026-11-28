//! Behaviour that needs Linux syscalls to set up or observe.

use super::*;
use crate::copy::plan::MethodCache;
use crate::copy::progress::Shared;
use crate::copy::{CopyPlan, Durability, Schedule};
use crate::volume::FsKind;
use rustix::fs::{Gid, XattrFlags, chown, getxattr, mknodat, setxattr};
use std::fs;
use std::os::unix::fs::{FileExt, MetadataExt, PermissionsExt, symlink};
use tempfile::{TempDir, tempdir};

/// Every file takes the large-file, uncached path.
fn plan(methods: &'static [Method]) -> CopyPlan {
    CopyPlan {
        workers: 1,
        schedule: Schedule::Streaming,
        methods,
        buf_size: 4096,
        large_file: 1,
        uncached_from: Some(1),
        durability: Durability::None,
        experiment: None,
        verify: false,
    }
}

fn with_ctx<R>(plan: &CopyPlan, cache: &MethodCache, f: impl FnOnce(&FileCtx<'_>) -> R) -> R {
    let shared = Shared::new(Box::new(|| {}));
    f(&FileCtx {
        plan,
        cache,
        shared: &shared,
        caps: FsCaps::for_fs(FsKind::Ext4),
        durable: false,
        pair: "",
    })
}

fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 % 251) as u8).collect()
}

fn open_in(dir: &Path, name: &str) -> Src {
    open_file(&Dir::open(dir).unwrap(), name.as_ref()).unwrap()
}

/// Copies the already opened `src` to `dir/copy`.
fn copy_opened(plan: &CopyPlan, cache: &MethodCache, src: &Src, dir: &Path) -> io::Result<Copied> {
    let d = Dir::open(dir).unwrap();
    with_ctx(plan, cache, |ctx| {
        copy_file(ctx, src, &d, "src".as_ref(), &d, "copy".as_ref(), None)
    })
}

fn fifo(path: &Path, mode: u32) {
    let mode = Mode::from_raw_mode(mode);
    mknodat(CWD, path, FileType::Fifo, mode, 0).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode.as_raw_mode())).unwrap();
}

/// An 8 MiB file with two data blocks, a hole between them and a trailing hole.
fn sparse_file(path: &Path) {
    let f = fs::File::create(path).unwrap();
    f.set_len(8 << 20).unwrap();
    f.write_all_at(&pattern(4096), 0).unwrap();
    f.write_all_at(&pattern(5000), 4 << 20).unwrap();
    f.sync_all().unwrap();
}

fn assert_sparse_copy(plan: CopyPlan) {
    let t = tempdir().unwrap();
    sparse_file(&t.path().join("src"));
    let src = open_in(t.path(), "src");
    copy_opened(&plan, &MethodCache::default(), &src, t.path()).unwrap();
    let copy = t.path().join("copy");
    let label = format!("{:?} {:?}", plan.experiment, plan.methods);
    assert!(
        fs::read(&copy).unwrap() == fs::read(t.path().join("src")).unwrap(),
        "{label}: content differs"
    );
    let allocated = fs::metadata(&copy).unwrap().blocks() * 512;
    assert!(
        !src.meta().sparse || allocated < 8 << 20,
        "{label}: holes were filled"
    );
}

#[test]
fn every_method_keeps_the_holes_of_a_sparse_file() {
    assert_sparse_copy(plan(&[Method::CopyFileRange]));
    assert_sparse_copy(plan(&[Method::Sendfile]));
    assert_sparse_copy(plan(&[Method::ReadWrite]));
    for experiment in [Method::ParallelRanged, Method::ODirect] {
        assert_sparse_copy(CopyPlan {
            experiment: Some(experiment),
            ..plan(&[Method::ReadWrite])
        });
    }
}

#[test]
fn a_file_that_grows_after_open_is_copied_as_it_was() {
    for methods in [&[Method::ReadWrite][..], &[Method::Sendfile][..]] {
        let t = tempdir().unwrap();
        let data = pattern(10_000);
        fs::write(t.path().join("src"), &data).unwrap();
        let src = open_in(t.path(), "src");
        fs::write(t.path().join("src"), pattern(20_000)).unwrap();
        copy_opened(&plan(methods), &MethodCache::default(), &src, t.path()).unwrap();
        assert_eq!(fs::read(t.path().join("copy")).unwrap(), data);
    }
}

#[test]
fn a_file_reporting_no_size_is_copied_to_its_end() {
    let t = tempdir().unwrap();
    let src = open_in(Path::new("/proc"), "version");
    assert_eq!(src.meta().size, 0);
    let plan = plan(&[Method::ReadWrite]);
    copy_opened(&plan, &MethodCache::default(), &src, t.path()).unwrap();
    assert_eq!(
        fs::read(t.path().join("copy")).unwrap(),
        fs::read("/proc/version").unwrap()
    );
}

#[test]
fn disabled_and_foreign_methods_are_not_run() {
    let t = tempdir().unwrap();
    fs::write(t.path().join("src"), b"data").unwrap();
    let src = open_in(t.path(), "src");
    let cache = MethodCache::default();
    cache.disable(Method::CopyFileRange);
    for methods in [&[Method::CopyFileRange][..], &[Method::CloneFileAt][..]] {
        let err = copy_opened(&plan(methods), &cache, &src, t.path()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Unsupported);
        assert!(!t.path().join("copy").exists());
    }
}

#[test]
fn a_clone_that_reports_success_has_cloned_the_data() {
    let t = tempdir().unwrap();
    fs::write(t.path().join("src"), b"data").unwrap();
    let src = open_in(t.path(), "src");
    let out = fs::File::create(t.path().join("copy")).unwrap();
    let plan = plan(&[Method::Ficlone]);
    // No regions: only a real clone can produce the content.
    let result = with_ctx(&plan, &MethodCache::default(), |ctx| {
        let meter = &mut ctx.meter();
        run_method(Method::Ficlone, ctx, &src, out.as_fd(), &[], meter, false)
    });
    if result.is_ok() {
        assert_eq!(fs::read(t.path().join("copy")).unwrap(), b"data");
    }
}

#[test]
fn copy_file_range_that_copies_nothing_is_not_a_success() {
    let t = tempdir().unwrap();
    fs::write(t.path().join("src"), pattern(1000)).unwrap();
    let src = open_in(t.path(), "src");
    fs::File::create(t.path().join("src")).unwrap();
    let out = fs::File::create(t.path().join("copy")).unwrap();
    let plan = plan(&[Method::ReadWrite]);
    let run = |kind, regions: &[(u64, u64)]| {
        with_ctx(&plan, &MethodCache::default(), |ctx| {
            let meter = &mut ctx.meter();
            linux::copy_ranges(ctx, &src, out.as_fd(), regions, meter, kind, false)
        })
    };
    let err = run(linux::Kind::CopyFileRange, &[(0, 1000)]).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    run(linux::Kind::Sendfile, &[(0, 1000)]).unwrap();
    run(linux::Kind::CopyFileRange, &[]).unwrap();
}

#[test]
fn experimental_methods_apply_only_to_the_files_they_suit() {
    let t = tempdir().unwrap();
    fs::write(t.path().join("src"), b"data").unwrap();
    let mut src = open_in(t.path(), "src");
    let uring = cfg!(feature = "uring");
    for method in [Method::ParallelRanged, Method::ODirect] {
        assert!(applies(method, &src, true));
        assert!(!applies(method, &src, false));
    }
    assert!(applies(Method::ReadWrite, &src, false));
    assert_eq!(applies(Method::IoUring, &src, false), uring);
    src.meta.size = experimental::URING_MAX_FILE;
    assert_eq!(applies(Method::IoUring, &src, false), uring);
    src.meta.size += 1;
    assert!(!applies(Method::IoUring, &src, false));
    src.meta.size = 4;
    src.meta.sparse = true;
    for method in [Method::IoUring, Method::ParallelRanged, Method::ODirect] {
        assert!(!applies(method, &src, true));
    }
}

#[test]
fn direct_copy_writes_a_ragged_tail_and_restores_the_flags() {
    let t = tempdir().unwrap();
    for len in [4096, 100] {
        let data = pattern(len);
        fs::write(t.path().join("src"), &data).unwrap();
        let src = open_in(t.path(), "src");
        let out = fs::File::create(t.path().join("copy")).unwrap();
        let plan = plan(&[Method::ReadWrite]);
        let result = with_ctx(&plan, &MethodCache::default(), |ctx| {
            experimental::direct_copy(ctx, &src, out.as_fd(), &mut ctx.meter())
        });
        // A filesystem without O_DIRECT already refuses the aligned file.
        if len == 4096 && result.is_err() {
            return;
        }
        result.unwrap();
        assert_eq!(fs::read(t.path().join("copy")).unwrap(), data);
        let flags = rustix::fs::fcntl_getfl(&out).unwrap();
        assert!(!flags.contains(OFlags::DIRECT));
    }
}

#[test]
fn preallocation_reports_its_errors_and_reserves_the_size() {
    let t = tempdir().unwrap();
    let path = t.path().join("f");
    let writable = fs::File::create(&path).unwrap();
    let read_only = fs::File::open(&path).unwrap();
    assert!(prepare_large(read_only.as_fd(), read_only.as_fd(), 4096, false).is_err());
    prepare_large(read_only.as_fd(), writable.as_fd(), 4096, false).unwrap();
    // Filesystems without fallocate leave the file empty.
    assert!([0, 4096].contains(&fs::metadata(&path).unwrap().len()));
}

#[test]
fn opening_a_source_neither_follows_a_symlink_nor_blocks_on_a_fifo() {
    let t = tempdir().unwrap();
    fs::write(t.path().join("target"), b"secret").unwrap();
    symlink("target", t.path().join("link")).unwrap();
    fifo(&t.path().join("pipe"), 0o600);
    let dir = Dir::open(t.path()).unwrap();
    assert!(open_file(&dir, "link".as_ref()).is_err());
    let pipe = open_file(&dir, "pipe".as_ref()).unwrap();
    assert_eq!(pipe.meta().kind, EntryKind::Other);
}

#[test]
fn syncing_opens_the_named_file_itself() {
    let t = tempdir().unwrap();
    fs::write(t.path().join("f"), b"x").unwrap();
    symlink("f", t.path().join("link")).unwrap();
    let dir = Dir::open(t.path()).unwrap();
    sync_file(&dir, "f".as_ref()).unwrap();
    assert!(sync_file(&dir, "missing".as_ref()).is_err());
    assert!(sync_file(&dir, "link".as_ref()).is_err());
    barrier(t.path()).unwrap();
    assert!(barrier(&t.path().join("missing")).is_err());
}

#[test]
fn a_file_without_holes_is_not_sparse() {
    let t = tempdir().unwrap();
    fs::File::create(t.path().join("empty")).unwrap();
    fs::write(t.path().join("dense"), pattern(8192)).unwrap();
    assert!(!lstat(&t.path().join("empty")).unwrap().sparse);
    let dense = fs::File::open(t.path().join("dense")).unwrap();
    assert!(!has_hole(dense.as_fd(), 8192));
}

#[test]
fn entries_without_a_d_type_are_classified_by_stat() {
    let t = tempdir().unwrap();
    fs::write(t.path().join("f"), b"x").unwrap();
    let dir = Dir::open(t.path()).unwrap();
    let kind = |name: &str| dir.entry_kind(name.as_ref(), FileType::Unknown);
    assert_eq!(kind("f").unwrap(), Some(EntryKind::File));
    assert_eq!(kind("vanished").unwrap(), None);
    assert!(kind(&"n".repeat(300)).is_err());
}

/// A group of this user other than the effective one; containers may have none.
fn other_group() -> Option<u32> {
    let egid = rustix::process::getegid().as_raw();
    let groups = rustix::process::getgroups().ok()?;
    groups.into_iter().map(Gid::as_raw).find(|&g| g != egid)
}

#[test]
fn the_effective_ids_are_those_of_new_files() {
    let t = tempdir().unwrap();
    fs::write(t.path().join("f"), b"x").unwrap();
    let m = fs::metadata(t.path().join("f")).unwrap();
    assert_eq!(ids(), (m.uid(), m.gid()));
}

#[test]
fn the_group_is_kept_only_for_files_we_own() {
    let Some(group) = other_group() else { return };
    let t = tempdir().unwrap();
    let path = t.path().join("f");
    let file = fs::File::create(&path).unwrap();
    let own = lstat(&path).unwrap();
    let (euid, egid) = ids();
    let foreign = Meta {
        uid: euid + 1,
        gid: group,
        ..own
    };
    // Root takes the source owner as it is.
    if euid != 0 {
        set_owner(file.as_fd(), &foreign);
        assert_eq!(fs::metadata(&path).unwrap().gid(), egid);
    }
    set_owner(file.as_fd(), &Meta { gid: group, ..own });
    assert_eq!(fs::metadata(&path).unwrap().gid(), group);
}

#[test]
fn folder_attributes_include_group_and_xattrs() {
    let t = tempdir().unwrap();
    let (a, b) = (t.path().join("a"), t.path().join("b"));
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    let group = other_group();
    if let Some(g) = group {
        chown(&a, None, Some(Gid::from_raw(g))).unwrap();
    }
    let xattrs = setxattr(&a, "user.fx", b"dir", XattrFlags::empty()).is_ok();
    let (src, dst) = (Dir::open(&a).unwrap(), Dir::open(&b).unwrap());
    let meta = src.stat().unwrap();
    let plan = plan(&[Method::ReadWrite]);
    let warnings = with_ctx(&plan, &MethodCache::default(), |ctx| {
        copy_dir_attrs(ctx, &src, &dst, &meta)
    });
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(dst.stat().unwrap().gid, meta.gid);
    if xattrs {
        let mut value = [0u8; 8];
        let n = getxattr(&b, "user.fx", &mut value[..]).unwrap();
        assert_eq!(&value[..n], b"dir");
    }
}

#[test]
fn xattrs_that_cannot_be_listed_or_written_are_warnings() {
    let t = tempdir().unwrap();
    let path = t.path().join("f");
    fs::write(&path, b"x").unwrap();
    let file = fs::File::open(&path).unwrap();

    // An `O_PATH` descriptor refuses `flistxattr`.
    let unlistable = openat(CWD, &path, OFlags::PATH, Mode::empty()).unwrap();
    let mut warnings = Vec::new();
    linux::copy_xattrs(unlistable.as_fd(), file.as_fd(), &mut warnings);
    assert_eq!(warnings.len(), 1, "{warnings:?}");

    if setxattr(&path, "user.fx", b"v", XattrFlags::empty()).is_err() {
        return; // the temp filesystem has no user xattrs
    }
    // FIFOs refuse `user.*` attributes.
    fifo(&t.path().join("pipe"), 0o600);
    let flags = OFlags::RDONLY | OFlags::NONBLOCK;
    let pipe = openat(CWD, t.path().join("pipe"), flags, Mode::empty()).unwrap();
    warnings.clear();
    linux::copy_xattrs(file.as_fd(), pipe.as_fd(), &mut warnings);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

/// ext4 caps all attributes of a file at one block, so this needs tmpfs.
fn shm_dir() -> Option<TempDir> {
    tempfile::tempdir_in("/dev/shm").ok()
}

#[test]
fn long_xattr_lists_and_large_values_are_copied_whole() {
    let Some(t) = shm_dir() else { return };
    let (a, b) = (t.path().join("a"), t.path().join("b"));
    fs::write(&a, b"x").unwrap();
    let names: Vec<String> = (0..24)
        .map(|i| format!("user.{i:02}{}", "n".repeat(200)))
        .collect();
    let large = pattern(20_000);
    let set = |name: &str, value: &[u8]| setxattr(&a, name, value, XattrFlags::empty()).is_ok();
    if !set("user.large", &large) || !names.iter().all(|n| set(n, b"v")) {
        return; // no user xattrs on this tmpfs
    }
    let src = fs::File::open(&a).unwrap();
    let dst = fs::File::create(&b).unwrap();
    let mut warnings = Vec::new();
    linux::copy_xattrs(src.as_fd(), dst.as_fd(), &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut value = vec![0u8; large.len()];
    let n = getxattr(&b, "user.large", &mut value[..]).unwrap();
    assert_eq!(&value[..n], large);
    for name in &names {
        assert_eq!(getxattr(&b, name.as_str(), &mut value[..]), Ok(1));
    }
}

#[test]
fn a_copied_fifo_keeps_its_permissions() {
    let t = tempdir().unwrap();
    // One mode the usual umasks would cut, one that has bits to gain.
    for (i, mode) in [0o666, 0o600].into_iter().enumerate() {
        let (src, name) = (t.path().join(format!("src{i}")), format!("dst{i}"));
        fifo(&src, mode);
        let dst = Dir::open(t.path()).unwrap();
        copy_special(&lstat(&src).unwrap(), &dst, name.as_ref()).unwrap();
        let copied = lstat(&t.path().join(name)).unwrap();
        assert_eq!(copied.mode & 0o7777, mode);
    }
}

#[test]
fn free_space_is_that_of_the_volume() {
    let t = tempdir().unwrap();
    assert!(free_space(t.path()).unwrap() > 1 << 20);
    assert_eq!(free_space(&t.path().join("missing")), None);
}

#[test]
fn disk_order_keys_tell_files_apart() {
    let t = tempdir().unwrap();
    for name in ["a", "b"] {
        let mut f = fs::File::create(t.path().join(name)).unwrap();
        io::Write::write_all(&mut f, &pattern(1 << 16)).unwrap();
        f.sync_all().unwrap();
    }
    let dir = Dir::open(t.path()).unwrap();
    let key = |name: &str| probe_file(&dir, name.as_ref()).unwrap().1;
    let (a, b) = (key("a"), key("b"));
    let fs_kind = crate::sys::linux::volume_info(t.path()).fs;
    // These filesystems implement FIEMAP; others may report nothing.
    if matches!(fs_kind, FsKind::Ext4 | FsKind::Btrfs | FsKind::Xfs) {
        assert!(a.is_some() && b.is_some(), "{a:?} {b:?}");
    }
    assert!(a.is_none() || a != b, "{a:?} {b:?}");
}

const FD_CHILD: &str = "FX_TEST_FD_LIMIT_CHILD";

/// Runs in a child process: the limit is per process and raised only once.
#[test]
fn the_open_file_limit_is_raised_to_the_hard_limit() {
    use rustix::process::{Resource, getrlimit};
    if std::env::var_os(FD_CHILD).is_some() {
        raise_fd_limit();
        let limit = getrlimit(Resource::Nofile);
        let cap = 1 << 20;
        assert_eq!(limit.current, Some(limit.maximum.unwrap_or(cap).min(cap)));
        return;
    }
    if getrlimit(Resource::Nofile)
        .maximum
        .is_some_and(|m| m <= 256)
    {
        return;
    }
    let output = std::process::Command::new("sh")
        .args(["-c", r#"ulimit -S -n 256 && exec "$0" "$@""#])
        .arg(std::env::current_exe().unwrap())
        .arg("the_open_file_limit_is_raised_to_the_hard_limit")
        .env(FD_CHILD, "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}"
    );
}
