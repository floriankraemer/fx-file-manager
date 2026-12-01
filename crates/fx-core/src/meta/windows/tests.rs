//! Real system calls, each on files inside its own temporary folder.

use crate::WalkControl;
use crate::meta::{
    ATTRIBUTE_HIDDEN, ATTRIBUTE_READONLY, DaclEdit, ModeChange, Right, Sid, WindowsChange,
    ZONE_STREAM, apply_windows, lookup_account, read, unblock,
};
use std::fs;
use std::path::{Path, PathBuf};

/// "Everyone", the same in every language.
fn everyone() -> Sid {
    Sid::from_bytes(&[1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0]).unwrap()
}

fn file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, vec![7u8; 10_000]).unwrap();
    path
}

fn apply(path: &Path, change: &WindowsChange) {
    let report = apply_windows(&[path.to_path_buf()], change, &WalkControl::default());
    assert_eq!(report.failed, 0, "{:?}", report.first_failure);
}

#[test]
fn a_file_is_described() {
    let dir = tempfile::tempdir().unwrap();
    let meta = read(&file(dir.path(), "a long file name.txt")).unwrap();
    let windows = meta.windows.unwrap();
    assert!(meta.size_on_disk.unwrap() >= 10_000);
    assert!(windows.file_id.is_some());
    assert_eq!(windows.links, Some(1));
    assert!(windows.volume.unwrap().root.ends_with('\\'));
    assert!(windows.streams.is_empty() && windows.version.is_none());
    let security = windows.security.unwrap();
    assert!(security.writable && security.owner.is_some());
    let dacl = security.dacl.unwrap();
    assert_eq!(security.sources.len(), dacl.aces.len());
    assert_eq!(security.accounts.len(), dacl.accounts().len());
}

#[test]
fn a_missing_file_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("gone");
    assert!(read(&gone).is_err());
    let change = WindowsChange {
        attributes: ModeChange {
            set: ATTRIBUTE_HIDDEN,
            clear: 0,
        },
        ..WindowsChange::default()
    };
    let report = apply_windows(&[gone], &change, &WalkControl::default());
    assert_eq!(report.failed, 1);
}

#[test]
fn attributes_are_set_and_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a");
    let bits = ATTRIBUTE_HIDDEN | ATTRIBUTE_READONLY;
    let change = |set, clear| WindowsChange {
        attributes: ModeChange { set, clear },
        ..WindowsChange::default()
    };
    apply(&path, &change(bits, 0));
    let attributes = || read(&path).unwrap().windows.unwrap().attributes;
    assert_eq!(attributes() & bits, bits);
    apply(&path, &change(0, bits));
    assert_eq!(attributes() & bits, 0);
}

#[test]
fn an_account_can_be_added_changed_and_removed() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a");
    let everyone = everyone();
    let change = |acl| WindowsChange {
        acl,
        ..WindowsChange::default()
    };
    let dacl = || {
        read(&path)
            .unwrap()
            .windows
            .unwrap()
            .security
            .unwrap()
            .dacl
            .unwrap()
    };
    apply(&path, &change(vec![DaclEdit::Add(everyone.clone())]));
    assert!(Right::ReadExecute.is_in(dacl().granted(&everyone, true).own, true));
    apply(&path, &change(vec![DaclEdit::Remove(everyone.clone())]));
    assert!(!dacl().has_own_entry(&everyone));
}

#[test]
fn replacing_drops_own_entries_inside() {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().join("top");
    fs::create_dir(&top).unwrap();
    let child = file(&top, "child");
    let everyone = everyone();
    let add = |path: &Path| {
        apply(
            path,
            &WindowsChange {
                acl: vec![DaclEdit::Add(everyone.clone())],
                ..WindowsChange::default()
            },
        )
    };
    add(&child);
    add(&top);
    apply(
        &top,
        &WindowsChange {
            replace_children: true,
            ..WindowsChange::default()
        },
    );
    let security = read(&child).unwrap().windows.unwrap().security.unwrap();
    let dacl = security.dacl.unwrap();
    assert!(!dacl.has_own_entry(&everyone));
    assert!(dacl.granted(&everyone, true).inherited != 0);
}

#[test]
fn unknown_names_are_not_accounts() {
    assert!(lookup_account("fx-no-such-account-7f3a").is_err());
    assert!(lookup_account("").is_err());
}

#[test]
fn data_streams_are_listed_and_a_download_can_be_unblocked() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "setup.exe");
    let mut mark = path.clone().into_os_string();
    mark.push(":Zone.Identifier");
    fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    let streams = || read(&path).unwrap().windows.unwrap().streams;
    assert_eq!(streams()[0].name, ZONE_STREAM);
    assert_eq!(streams()[0].zone, Some(3));
    unblock(&path).unwrap();
    assert!(streams().is_empty());
    assert_eq!(fs::read(&path).unwrap().len(), 10_000);
}

#[test]
fn a_program_without_a_version_resource_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let windows = read(&file(dir.path(), "fake.exe"))
        .unwrap()
        .windows
        .unwrap();
    assert_eq!(windows.version, None);
}

#[test]
fn a_junction_is_neither_written_through_nor_entered() {
    use crate::meta::{Dacl, WindowsStore};
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    let junction = dir.path().join("junction");
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([&junction, &target])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let store = super::System;
    assert!(store.set_dacl(&junction, &Dacl::default(), false).is_err());
    assert!(store.pin(&junction).is_err());
    assert!(store.pin(&target).is_ok());
}

#[test]
fn a_pinned_folder_and_the_one_above_cannot_be_renamed() {
    use crate::meta::WindowsStore;
    let dir = tempfile::tempdir().unwrap();
    let above = dir.path().join("above");
    let folder = above.join("folder");
    fs::create_dir_all(&folder).unwrap();
    let pin = super::System.pin(&folder).unwrap();
    assert!(fs::rename(&folder, above.join("other")).is_err());
    assert!(fs::rename(&above, dir.path().join("other")).is_err());
    drop(pin);
    assert!(fs::rename(&folder, above.join("other")).is_ok());
}
