#![cfg(unix)]

use super::super::{Item, Properties, TabKind};
use super::fixtures::{matrix, notes, value_of};
use crate::{t, tn, tr};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

fn wait(properties: &mut Properties, done: impl Fn(&Properties) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(properties) {
        assert!(Instant::now() < deadline, "properties did not get there");
        properties.poll();
        thread::sleep(Duration::from_millis(1));
    }
}

fn settle(properties: &mut Properties) {
    wait(properties, |p| !p.busy());
}

fn open(paths: &[&Path]) -> Properties {
    let paths = paths.iter().map(|p| p.to_path_buf()).collect();
    let mut properties = Properties::open(paths, Arc::new(|| {})).unwrap();
    settle(&mut properties);
    properties
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o7777
}

fn file(dir: &Path, name: &str, mode: u32) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, b"").unwrap();
    set_mode(&path, mode);
    path
}

/// `site/{a, link -> ../outside}` next to `outside`.
fn site() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let site = dir.path().join("site");
    fs::create_dir(&site).unwrap();
    set_mode(&site, 0o755);
    file(&site, "a", 0o644);
    file(dir.path(), "outside", 0o600);
    symlink("../outside", site.join("link")).unwrap();
    (dir, site)
}

fn permissions(properties: &Properties) -> &[Item] {
    let tab = properties
        .tabs()
        .iter()
        .find(|tab| tab.kind == TabKind::Permissions);
    &tab.expect("no permissions tab").items
}

fn octal(properties: &Properties) -> String {
    value_of(permissions(properties), "props.octal").unwrap()
}

#[test]
fn a_toggled_box_is_shown_applied_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a", 0o644);
    let mut properties = open(&[&path]);
    assert!(!properties.can_apply());
    properties.toggle(0o100);
    assert_eq!(octal(&properties), "0744");
    assert_eq!(mode(&path), 0o644, "not before apply");
    assert!(properties.can_apply());
    properties.apply();
    assert!(properties.applying() && properties.busy());
    properties.toggle(0o001);
    settle(&mut properties);
    assert_eq!(mode(&path), 0o744);
    assert_eq!(octal(&properties), "0744");
    assert_eq!(properties.error(), None);
    assert!(!properties.applying() && !properties.can_apply());
    assert!(!properties.should_close());
}

#[test]
fn a_typed_number_is_applied_and_a_wrong_one_blocks_apply_and_ok() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a", 0o644);
    let mut properties = open(&[&path]);
    properties.type_octal("60");
    assert!(!properties.can_apply());
    properties.confirm();
    assert!(!properties.should_close());
    assert!(permissions(&properties).iter().any(|item| matches!(
        item,
        Item::Octal { error: Some(e), .. } if e == t("props.octal_invalid")
    )));
    properties.type_octal("600");
    properties.confirm();
    wait(&mut properties, Properties::should_close);
    assert_eq!(mode(&path), 0o600);
}

#[test]
fn a_selection_gets_only_the_changed_bits() {
    let dir = tempfile::tempdir().unwrap();
    let a = file(dir.path(), "a", 0o600);
    let b = file(dir.path(), "b", 0o755);
    let mut properties = open(&[&a, &b]);
    assert_eq!(octal(&properties), "");
    properties.toggle(0o020);
    properties.apply();
    settle(&mut properties);
    assert_eq!((mode(&a), mode(&b)), (0o620, 0o775));
}

#[test]
fn a_recursive_apply_waits_for_yes_and_skips_links() {
    let (dir, site) = site();
    let mut properties = open(&[&site]);
    properties.set_recursive(true);
    assert!(!properties.can_apply(), "there is no change yet");
    properties.toggle(0o020);
    properties.apply();
    assert_eq!(
        properties.confirmation(),
        Some(tr("props.confirm_recursive", &[("name", "site")]))
    );
    assert!(!properties.can_apply() && !properties.busy());
    let question = properties.confirmation();
    properties.set_recursive(false);
    assert_eq!(properties.confirmation(), question, "answer it first");
    properties.toggle(0o002);
    properties.apply();
    properties.confirm();
    assert!(!properties.should_close());
    assert_eq!(mode(&site.join("a")), 0o644);
    properties.confirm_recursive();
    assert_eq!(properties.confirmation(), None);
    settle(&mut properties);
    assert_eq!((mode(&site), mode(&site.join("a"))), (0o775, 0o664));
    assert_eq!(mode(&dir.path().join("outside")), 0o600);
    assert_eq!(properties.error(), None);
}

#[test]
fn without_the_option_the_content_stays() {
    let (_dir, site) = site();
    let mut properties = open(&[&site]);
    properties.toggle(0o020);
    properties.apply();
    assert_eq!(properties.confirmation(), None);
    settle(&mut properties);
    assert_eq!((mode(&site), mode(&site.join("a"))), (0o775, 0o644));
}

#[test]
fn saying_no_writes_nothing_and_keeps_the_changes() {
    let (_dir, site) = site();
    let mut properties = open(&[&site]);
    properties.set_recursive(true);
    properties.toggle(0o020);
    properties.confirm();
    assert!(properties.confirmation().is_some());
    properties.cancel_recursive();
    assert_eq!(properties.confirmation(), None);
    properties.confirm_recursive();
    assert!(!properties.applying(), "there is no question to answer");
    assert!(properties.can_apply() && !properties.should_close());
    assert_eq!(mode(&site), 0o755);
    properties.apply();
    properties.confirm_recursive();
    settle(&mut properties);
    assert!(!properties.should_close(), "the earlier OK was withdrawn");
}

#[test]
fn ok_closes_after_the_confirmed_apply() {
    let (_dir, site) = site();
    let mut properties = open(&[&site]);
    properties.set_recursive(true);
    properties.toggle(0o020);
    properties.confirm();
    assert!(!properties.should_close());
    properties.confirm_recursive();
    wait(&mut properties, Properties::should_close);
    assert_eq!(mode(&site.join("a")), 0o664);
}

#[test]
fn a_selection_with_a_folder_asks_with_a_count() {
    let (dir, site) = site();
    let other = file(dir.path(), "b", 0o644);
    let mut properties = open(&[&site, &other]);
    properties.set_recursive(true);
    properties.toggle(0o020);
    properties.apply();
    assert_eq!(
        properties.confirmation(),
        Some(tn("props.confirm_recursive_items", 2, &[]))
    );
}

#[test]
fn failures_are_counted_shown_and_keep_the_window_open() {
    if is_root() {
        return;
    }
    let (_dir, site) = site();
    let locked = site.join("locked");
    fs::create_dir(&locked).unwrap();
    set_mode(&locked, 0o000);
    let mut properties = open(&[&site]);
    properties.set_recursive(true);
    properties.toggle(0o002);
    properties.confirm();
    properties.confirm_recursive();
    wait(&mut properties, |p| p.error().is_some());
    settle(&mut properties);
    set_mode(&locked, 0o755);
    let args = [
        ("changed", tn("props.items", 3, &[])),
        ("error", t("os_error.permission_denied").to_owned()),
        ("path", locked.display().to_string()),
    ];
    let args: Vec<(&str, &str)> = args.iter().map(|(k, v)| (*k, v.as_str())).collect();
    assert_eq!(
        properties.error().unwrap(),
        tn("props.apply_failed", 1, &args)
    );
    assert!(!properties.should_close() && !properties.can_apply());
    assert_eq!(mode(&site), 0o757);
}

#[test]
fn an_entry_that_vanished_before_apply_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a", 0o644);
    let mut properties = open(&[&path]);
    properties.toggle(0o100);
    fs::remove_file(&path).unwrap();
    properties.apply();
    wait(&mut properties, |p| p.error().is_some());
    assert!(
        properties
            .error()
            .unwrap()
            .contains(t("os_error.not_found"))
    );
}

#[test]
fn the_new_name_gets_the_new_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(&[&file(dir.path(), "a", 0o644)]);
    *properties.name_draft() = "b".into();
    properties.toggle(0o100);
    properties.apply();
    wait(&mut properties, |p| {
        p.paths()[0].ends_with("b") && !p.busy()
    });
    assert_eq!(mode(&dir.path().join("b")), 0o744);
    assert_eq!(properties.error(), None);
}

#[test]
fn a_failed_rename_writes_no_permissions_and_keeps_them_pending() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a", 0o644);
    file(dir.path(), "b", 0o644);
    let mut properties = open(&[&path]);
    *properties.name_draft() = "b".into();
    properties.toggle(0o100);
    properties.apply();
    wait(&mut properties, |p| p.error().is_some());
    assert_eq!(mode(&path), 0o644);
    assert_eq!(octal(&properties), "0744");
    assert!(properties.can_apply());
}

#[test]
fn a_group_outside_the_users_own_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(&[&file(dir.path(), "a", 0o644)]);
    properties.choose_group(u32::MAX - 7);
    assert!(!properties.can_apply());
}

#[test]
fn another_own_group_is_applied() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a", 0o644);
    let current = fs::metadata(&path).unwrap().gid();
    let groups = fx_core::meta::identity().groups;
    let Some((gid, _)) = groups.into_iter().find(|(gid, _)| *gid != current) else {
        return;
    };
    let mut properties = open(&[&path]);
    properties.choose_group(gid);
    properties.apply();
    settle(&mut properties);
    assert_eq!(fs::metadata(&path).unwrap().gid(), gid);
}

#[test]
fn nothing_can_be_edited_before_the_entries_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a", 0o644);
    let mut properties = Properties::open(vec![path], Arc::new(|| {})).unwrap();
    properties.toggle(0o100);
    properties.type_octal("777");
    properties.set_recursive(true);
    assert!(!properties.can_apply());
    settle(&mut properties);
    assert_eq!(octal(&properties), "0644");
}

#[test]
fn a_link_cannot_be_edited() {
    let (_dir, site) = site();
    let mut properties = open(&[&site.join("link")]);
    properties.toggle(0o020);
    assert!(!properties.can_apply());
    assert_eq!(notes(permissions(&properties)).len(), 1);
    assert_eq!(matrix(permissions(&properties)).1.len(), 3);
}

#[test]
fn closing_without_applying_writes_nothing() {
    let (_dir, site) = site();
    let mut properties = open(&[&site]);
    properties.set_recursive(true);
    properties.toggle(0o020);
    properties.apply();
    drop(properties);
    assert_eq!((mode(&site), mode(&site.join("a"))), (0o755, 0o644));
}

fn is_root() -> bool {
    fx_core::meta::identity().uid == 0
}

#[test]
fn a_recursive_apply_writes_a_choice_the_folder_already_has() {
    let (_dir, site) = site();
    set_mode(&site.join("a"), 0o600);
    let mut properties = open(&[&site]);
    properties.toggle(0o004);
    properties.toggle(0o004);
    assert!(
        !properties.can_apply(),
        "the folder itself would not change"
    );
    properties.set_recursive(true);
    properties.confirm();
    properties.confirm_recursive();
    wait(&mut properties, Properties::should_close);
    assert_eq!((mode(&site), mode(&site.join("a"))), (0o755, 0o604));
}

#[test]
fn only_a_group_of_the_user_can_be_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a", 0o644);
    let mut properties = open(&[&path]);
    // A made-up group: it is chosen but never applied.
    let other = fs::metadata(&path).unwrap().gid() + 1;
    properties.identity.groups.retain(|(gid, _)| *gid != other);
    properties.choose_group(other);
    assert!(!properties.can_apply(), "not one of the user's groups");
    properties.identity.groups.push((other, None));
    properties.choose_group(other);
    assert!(properties.can_apply());
}
