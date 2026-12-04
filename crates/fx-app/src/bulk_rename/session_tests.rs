use super::{DirNames, target_exists};
use std::ffi::OsString;
use std::fs;

fn names(dir: &std::path::Path, list: &[&str]) -> DirNames {
    let set = list.iter().map(OsString::from).collect();
    DirNames::from([(dir.to_path_buf(), set)])
}

#[test]
fn a_known_directory_is_answered_from_its_names_without_a_stat() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("on_disk_only"), b"").unwrap();
    let known = names(dir.path(), &["listed", ".hidden"]);
    assert!(target_exists(&known, &dir.path().join("listed")));
    assert!(target_exists(&known, &dir.path().join(".hidden")));
    assert!(!target_exists(&known, &dir.path().join("on_disk_only")));
}

#[test]
fn an_unknown_directory_falls_back_to_a_stat() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a"), b"").unwrap();
    let other = names(&dir.path().join("elsewhere"), &[]);
    assert!(target_exists(&other, &dir.path().join("a")));
    assert!(!target_exists(&other, &dir.path().join("b")));
}
