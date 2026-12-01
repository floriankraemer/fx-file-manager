use super::*;
use std::fs;

#[test]
fn a_file_has_its_length_times_and_volume() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    fs::write(&path, b"hello").unwrap();
    let meta = read(&path).unwrap();
    assert_eq!((meta.kind, meta.len), (EntryKind::File, 5));
    assert!(meta.modified.is_some() && meta.accessed.is_some());
    assert_eq!(meta.link_target, None);
}

#[test]
fn a_folder_is_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(read(dir.path()).unwrap().kind, EntryKind::Dir);
}

#[test]
fn a_missing_entry_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let err = read(&dir.path().join("gone")).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::NotFound);
}

#[test]
fn the_volume_of_a_file_is_probed_at_its_folder() {
    assert_eq!(
        volume_dir(Path::new("/a/b"), EntryKind::File),
        Path::new("/a")
    );
    assert_eq!(
        volume_dir(Path::new("/a/b"), EntryKind::Dir),
        Path::new("/a/b")
    );
    assert_eq!(volume_dir(Path::new("b"), EntryKind::File), Path::new("."));
}

#[test]
fn the_filesystem_is_named_by_the_mount_or_else_by_its_kind() {
    let mount = Mount {
        mount_point: "/".into(),
        device: String::new(),
        fs_type: "fuse.sshfs".into(),
        source: String::new(),
        options: String::new(),
    };
    let named = |mount, kind| fs_name(mount, kind);
    assert_eq!(
        named(Some(&mount), FsKind::Ntfs).as_deref(),
        Some("fuse.sshfs")
    );
    assert_eq!(named(None, FsKind::Ntfs).as_deref(), Some("ntfs"));
    assert_eq!(named(None, FsKind::Other), None);
}

#[cfg(unix)]
mod unix_entries {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    #[test]
    fn mode_owner_and_allocation_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        fs::write(&path, vec![1u8; 9000]).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let meta = read(&path).unwrap();
        let unix = meta.unix.unwrap();
        let std = fs::metadata(&path).unwrap();
        assert_eq!(unix.mode & 0o7777, 0o640);
        assert_eq!((unix.uid, unix.gid), (std.uid(), std.gid()));
        assert_eq!((unix.inode, unix.links), (std.ino(), 1));
        assert_eq!(unix.block_size, std.blksize());
        assert_eq!(meta.size_on_disk, Some(std.blocks() * 512));
        assert!(meta.size_on_disk >= Some(8192));
    }

    #[test]
    fn the_identity_has_the_users_groups() {
        assert!(!identity().groups.is_empty());
    }

    #[test]
    fn space_is_reported_and_free_fits_in_total() {
        let dir = tempfile::tempdir().unwrap();
        let space = read(dir.path()).unwrap().volume.space.unwrap();
        assert!(space.total > 1 << 20 && space.free <= space.total);
        assert_eq!(super::super::space(Path::new("/no/such/dir")), None);
    }

    #[test]
    fn a_symlink_is_not_followed_even_when_it_dangles() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("l");
        symlink("nowhere", &link).unwrap();
        let meta = read(&link).unwrap();
        assert_eq!(meta.kind, EntryKind::Symlink);
        assert_eq!(meta.link_target, Some(PathBuf::from("nowhere")));
    }

    #[test]
    fn an_entry_behind_a_locked_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let locked = dir.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("f"), b"").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o0)).unwrap();
        let result = read(&locked.join("f"));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        // Root reads through any mode, so there is nothing to assert for it.
        if fs::metadata(dir.path()).unwrap().uid() != 0 {
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_entries {
    use super::*;
    use rustix::fs::{XattrFlags, lsetxattr};

    #[test]
    fn the_mount_comes_from_the_mount_table() {
        let volume = read(Path::new("/proc")).unwrap().volume;
        assert_eq!(volume.fs.as_deref(), Some("proc"));
        assert_eq!(volume.mount.unwrap().mount_point, Path::new("/proc"));
    }

    #[test]
    fn user_attributes_and_acl_entries_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        fs::write(&path, b"").unwrap();
        // user::rw-, user:0:rw-, group::r--, mask::rw-, other::r--
        let mut acl = 2u32.to_le_bytes().to_vec();
        for (tag, perm, id) in [
            (1u16, 6u16, u32::MAX),
            (2, 6, 0),
            (4, 4, u32::MAX),
            (16, 6, u32::MAX),
            (32, 4, u32::MAX),
        ] {
            acl.extend(tag.to_le_bytes());
            acl.extend(perm.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        let set = |name: &str, value: &[u8]| lsetxattr(&path, name, value, XattrFlags::empty());
        // A temp filesystem without attribute support has nothing to show.
        if set("user.comment", b"hi").is_err() || set("system.posix_acl_access", &acl).is_err() {
            return;
        }
        let meta = read(&path).unwrap();
        assert_eq!(
            meta.xattrs,
            [Xattr {
                name: "user.comment".into(),
                value: b"hi".to_vec()
            }]
        );
        let rows: Vec<_> = meta
            .acl
            .iter()
            .map(|r| (r.who.as_str(), r.perms.as_str()))
            .collect();
        assert_eq!(rows, [("user:root", "rw-"), ("mask", "rw-")]);
    }

    #[test]
    fn a_long_attribute_is_read_in_full() {
        let dir = tempfile::tempdir().unwrap();
        let value = vec![b'x'; 3000];
        // Skipped where the temp filesystem has no room for such an attribute.
        if lsetxattr(dir.path(), "user.long", &value, XattrFlags::empty()).is_ok() {
            assert_eq!(read(dir.path()).unwrap().xattrs[0].value, value);
        }
    }

    #[test]
    fn a_file_without_a_security_label_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let labelled = rustix::fs::lgetxattr(dir.path(), "security.selinux", &mut [0u8; 256][..]);
        if labelled.is_err() {
            assert_eq!(read(dir.path()).unwrap().selinux, None);
        }
    }

    #[test]
    fn an_entry_without_attributes_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let meta = read(dir.path()).unwrap();
        assert!(meta.xattrs.is_empty() && meta.acl.is_empty());
    }
}

#[cfg(target_os = "macos")]
mod macos_entries {
    use super::*;
    use std::process::Command;

    #[test]
    fn the_access_control_list_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        fs::write(&path, b"").unwrap();
        assert!(read(&path).unwrap().acl.is_empty());
        let status = Command::new("chmod")
            .args(["+a", "everyone deny delete"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let rows = read(&path).unwrap().acl;
        let _ = Command::new("chmod").arg("-N").arg(&path).status();
        assert_eq!(
            rows,
            [AclRow {
                who: "group:everyone".into(),
                perms: "deny delete".into()
            }]
        );
    }
}

#[test]
fn an_account_name_must_be_usable_before_it_is_looked_up() {
    for name in ["", "a\0b"] {
        let error = lookup_account(name).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{name:?}");
    }
    #[cfg(not(windows))]
    assert_eq!(
        lookup_account("sam").unwrap_err().kind(),
        io::ErrorKind::Unsupported
    );
}

#[cfg(target_os = "linux")]
#[test]
fn writes_of_other_systems_are_reported_for_every_entry() {
    let dir = tempfile::tempdir().unwrap();
    let paths = [dir.path().join("a"), dir.path().join("b")];
    let control = crate::WalkControl::default();
    let flags = apply_flags(&paths, ModeChange::default(), &control);
    let windows = apply_windows(&paths, &WindowsChange::default(), &control);
    for report in [flags, windows] {
        assert_eq!((report.changed, report.failed), (0, 2));
    }
    let error = remove_quarantine(&paths[0]).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Unsupported);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn the_current_user_owns_what_it_creates() {
    let dir = tempfile::tempdir().unwrap();
    let owner = read(dir.path()).unwrap().unix.unwrap().owner;
    assert_eq!(current_user(), owner);
}

#[cfg(unix)]
#[test]
fn the_size_on_disk_counts_whole_blocks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big");
    fs::write(&path, vec![1u8; 10_000]).unwrap();
    let meta = fs::symlink_metadata(&path).unwrap();
    let size = size_on_disk(&path, &meta).unwrap();
    assert!(size >= 10_000, "{size}");
    assert_eq!(size % 512, 0);
    let empty = dir.path().join("empty");
    fs::write(&empty, b"").unwrap();
    let meta = fs::symlink_metadata(&empty).unwrap();
    assert_eq!(size_on_disk(&empty, &meta), Some(0));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_file_carries_its_unix_facts_and_its_volume_space() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a");
    fs::write(&path, b"x").unwrap();
    let meta = read(&path).unwrap();
    assert!(meta.unix.is_some());
    let space = space(dir.path()).unwrap();
    assert!(space.total > 0 && space.free <= space.total, "{space:?}");
    assert!(meta.volume.space.is_some());
}

#[cfg(target_os = "linux")]
#[test]
fn the_mount_holding_a_folder_contains_it() {
    let dir = tempfile::tempdir().unwrap();
    let mount = current_mount(dir.path()).unwrap();
    assert!(!mount.fs_type.is_empty());
    let real = fs::canonicalize(dir.path()).unwrap();
    assert!(real.starts_with(&mount.mount_point));
    assert_eq!(current_mount(&dir.path().join("gone")), None);
}

#[test]
fn a_folder_too_deep_says_so() {
    assert_eq!(TooDeep.to_string(), "folders are nested too deeply");
}
