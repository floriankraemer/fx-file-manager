//! Row actions of the active tab: renaming limits, selection items and sync-provider placeholders.

use super::loading::list_view;
use super::tests::{row_of, settle};
use super::*;
use crate::tab::LoadState;
use fx_core::CloudStatus;
use std::fs;
use std::path::Path;

fn folder() -> (tempfile::TempDir, Explorer) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), b"x").unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();
    let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
    settle(&mut explorer);
    (dir, explorer)
}

#[test]
fn selection_items_say_which_rows_are_folders() {
    let (dir, mut explorer) = folder();
    explorer.active_mut().select_all();
    let selected = explorer.selection_items();
    let mut items: Vec<(&Path, bool)> = selected
        .iter()
        .map(|i| (i.path.as_path(), i.is_dir))
        .collect();
    items.sort();
    let (a, sub) = (dir.path().join("a.txt"), dir.path().join("sub"));
    assert_eq!(items, [(a.as_path(), false), (sub.as_path(), true)]);
}

#[test]
fn renaming_needs_a_selection() {
    let (_dir, explorer) = folder();
    assert!(!explorer.can_rename(0));
    assert!(explorer.can_rename(1));
    assert!(explorer.can_rename(2), "bulk rename works on local folders");
}

#[test]
fn rows_outside_the_listing_are_ignored() {
    let (_dir, mut explorer) = folder();
    explorer.activate(99);
    explorer.open_in_new_tab(99);
    explorer.open_with(99);
    assert_eq!(explorer.entry_path(99), None);
    assert_eq!(explorer.tabs().len(), 1);
    assert!(explorer.take_notice().is_none());
}

#[test]
fn rows_of_a_tab_that_is_still_loading_do_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
    explorer.activate(0);
    assert_eq!(explorer.entry_kind(0), None);
    assert_eq!(explorer.tabs().len(), 1);
}

#[test]
fn only_a_placeholder_row_offers_the_cloud_menu() {
    let (dir, mut explorer) = folder();
    let row = row_of(&explorer, "a.txt");
    assert!(!explorer.rows_have_cloud(&[row]));
    let Ok(mut view) = list_view(dir.path().to_path_buf(), Default::default()) else {
        panic!("cannot list");
    };
    let index = view
        .listing
        .entries
        .iter()
        .position(|e| view.listing.name(e) == "a.txt")
        .unwrap();
    view.listing.entries[index].cloud = Some(CloudStatus::OnlineOnly);
    let tab = explorer.active_mut();
    let generation = tab.begin_reload();
    tab.apply_load(generation, Ok(view));
    assert!(matches!(explorer.active().state(), LoadState::Loaded(_)));
    assert!(explorer.rows_have_cloud(&[row_of(&explorer, "a.txt")]));
    assert!(!explorer.rows_have_cloud(&[row_of(&explorer, "sub"), 99]));
}

#[cfg(not(windows))]
#[test]
fn a_refused_pin_names_the_file_and_the_reason() {
    let (_dir, mut explorer) = folder();
    let row = row_of(&explorer, "a.txt");
    explorer.active_mut().select(Some(row));
    explorer.set_cloud_pin(fx_core::CloudPin::Keep);
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    let notice = loop {
        assert!(Instant::now() < deadline, "no notice arrived");
        explorer.poll();
        if let Some(notice) = explorer.take_notice() {
            break notice;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    let expected = crate::tr(
        "cloud.pin_failed",
        &[("name", "a.txt"), ("reason", "unsupported")],
    );
    assert_eq!(notice.text, expected);
}
