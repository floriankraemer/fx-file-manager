//! `LocalFs` against the real file system.

use fx_core::{ByteRange, EntryKind, FileSystem, FsError, LocalFs, RemotePath, RemoveMode};
use std::io::{Read, Write};
use std::path::Path;

fn rp(path: &Path) -> RemotePath {
    LocalFs::remote_path(path).unwrap()
}

fn read_all(mut reader: Box<dyn Read + Send>) -> Vec<u8> {
    let mut out = Vec::new();
    reader.read_to_end(&mut out).unwrap();
    out
}

#[test]
fn list_reports_names_and_kinds() {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("f"), b"abc").unwrap();
    std::fs::create_dir(t.path().join("d")).unwrap();
    let listing = LocalFs.list(&rp(t.path())).unwrap();
    let mut seen: Vec<_> = listing
        .entries
        .iter()
        .map(|e| (listing.name(e).to_string_lossy().into_owned(), e.kind))
        .collect();
    seen.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        seen,
        vec![("d".into(), EntryKind::Dir), ("f".into(), EntryKind::File)]
    );
}

#[test]
fn list_of_a_missing_folder_is_not_found() {
    let t = tempfile::tempdir().unwrap();
    let error = LocalFs.list(&rp(&t.path().join("nope"))).err().unwrap();
    assert!(matches!(error, FsError::NotFound));
}

#[test]
fn stat_tells_file_folder_and_missing_apart() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("f");
    std::fs::write(&file, b"abcd").unwrap();
    let stat = LocalFs.stat(&rp(&file)).unwrap();
    assert_eq!((stat.kind, stat.size), (EntryKind::File, Some(4)));
    assert_eq!(LocalFs.stat(&rp(t.path())).unwrap().kind, EntryKind::Dir);
    assert!(matches!(
        LocalFs.stat(&rp(&t.path().join("x"))),
        Err(FsError::NotFound)
    ));
}

#[cfg(unix)]
#[test]
fn stat_does_not_follow_symlinks_and_reports_mode() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("f");
    std::fs::write(&file, b"x").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
    let link = t.path().join("l");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert_eq!(LocalFs.stat(&rp(&link)).unwrap().kind, EntryKind::Symlink);
    assert_eq!(LocalFs.stat(&rp(&file)).unwrap().mode, Some(0o640));
}

#[test]
fn open_read_honours_start_and_length() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("f");
    std::fs::write(&file, b"0123456789").unwrap();
    let path = rp(&file);
    let all = LocalFs.open_read(&path, ByteRange::FULL).unwrap();
    assert_eq!(read_all(all), b"0123456789");
    let tail = LocalFs
        .open_read(
            &path,
            ByteRange {
                start: 7,
                len: None,
            },
        )
        .unwrap();
    assert_eq!(read_all(tail), b"789");
    let window = LocalFs
        .open_read(
            &path,
            ByteRange {
                start: 2,
                len: Some(3),
            },
        )
        .unwrap();
    assert_eq!(read_all(window), b"234");
}

#[test]
fn committed_writes_stay_and_dropped_writes_vanish() {
    let t = tempfile::tempdir().unwrap();
    let (kept, dropped) = (t.path().join("kept"), t.path().join("dropped"));
    let mut writer = LocalFs.create_new(&rp(&kept), Some(2)).unwrap();
    writer.write_all(b"hi").unwrap();
    writer.commit().unwrap();
    let mut writer = LocalFs.create_new(&rp(&dropped), None).unwrap();
    writer.write_all(b"partial").unwrap();
    drop(writer);
    assert_eq!(std::fs::read(&kept).unwrap(), b"hi");
    assert!(!dropped.exists());
}

#[test]
fn create_new_never_replaces() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("f");
    std::fs::write(&file, b"old").unwrap();
    assert!(matches!(
        LocalFs.create_new(&rp(&file), None).err(),
        Some(FsError::AlreadyExists)
    ));
    assert_eq!(std::fs::read(&file).unwrap(), b"old");
}

#[test]
fn mkdir_fails_on_an_existing_name() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("d");
    LocalFs.mkdir(&rp(&dir)).unwrap();
    assert!(matches!(
        LocalFs.mkdir(&rp(&dir)),
        Err(FsError::AlreadyExists)
    ));
}

#[test]
fn rename_moves_but_never_replaces() {
    let t = tempfile::tempdir().unwrap();
    let [a, b, c] = ["a", "b", "c"].map(|n| t.path().join(n));
    std::fs::write(&a, "a").unwrap();
    std::fs::write(&b, "b").unwrap();
    assert!(matches!(
        LocalFs.rename(&rp(&a), &rp(&b)),
        Err(FsError::AlreadyExists)
    ));
    LocalFs.rename(&rp(&a), &rp(&c)).unwrap();
    assert_eq!(std::fs::read_to_string(&c).unwrap(), "a");
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "b");
}

#[test]
fn remove_modes_differ_on_folders() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("f"), b"x").unwrap();
    assert!(LocalFs.remove(&rp(&dir), RemoveMode::EmptyDir).is_err());
    assert!(dir.join("f").exists());
    LocalFs
        .remove(&rp(&dir.join("f")), RemoveMode::File)
        .unwrap();
    LocalFs.remove(&rp(&dir), RemoveMode::EmptyDir).unwrap();
    assert!(!dir.exists());
}

#[test]
fn remove_tree_deletes_everything_below() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("d");
    std::fs::create_dir_all(dir.join("a/b")).unwrap();
    std::fs::write(dir.join("a/b/f"), b"x").unwrap();
    LocalFs.remove(&rp(&dir), RemoveMode::Tree).unwrap();
    assert!(!dir.exists());
}

#[cfg(unix)]
#[test]
fn set_permissions_changes_the_mode() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("f");
    std::fs::write(&file, b"x").unwrap();
    LocalFs.set_permissions(&rp(&file), 0o600).unwrap();
    assert_eq!(LocalFs.stat(&rp(&file)).unwrap().mode, Some(0o600));
}

#[test]
fn local_caps_allow_everything_and_limit_nothing() {
    let caps = LocalFs.caps();
    assert!(caps.writable && caps.rename && caps.ranged_read && caps.open_with);
    assert_eq!(caps.max_streams, None);
}

#[test]
fn server_side_operations_are_unsupported_locally() {
    let p = RemotePath::root();
    assert!(matches!(
        LocalFs.server_copy(&p, &p),
        Err(FsError::Unsupported)
    ));
    assert!(matches!(
        LocalFs.server_move(&p, &p),
        Err(FsError::Unsupported)
    ));
    assert!(LocalFs.keep_alive().is_ok());
}
