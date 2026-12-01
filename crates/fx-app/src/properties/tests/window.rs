use super::super::{Item, Properties, TabKind};
use super::fixtures::{labelled, notes, value_of};
use crate::Explorer;
use crate::t;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::thread;
use std::time::{Duration, Instant};

fn open(paths: Vec<PathBuf>) -> Properties {
    let mut properties = Properties::open(paths, Arc::new(|| {})).unwrap();
    settle(&mut properties);
    properties
}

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

fn general(properties: &Properties) -> &[Item] {
    &properties.tabs()[0].items
}

fn file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, b"12345").unwrap();
    path
}

#[test]
fn nothing_selected_opens_nothing() {
    assert!(Properties::open(Vec::new(), Arc::new(|| {})).is_none());
}

#[test]
fn a_folder_is_read_and_counted_in_the_background() {
    let dir = tempfile::tempdir().unwrap();
    let site = dir.path().join("site");
    fs::create_dir_all(site.join("sub")).unwrap();
    file(&site, "a");
    file(&site.join("sub"), "b");
    let mut properties = Properties::open(vec![site.clone()], Arc::new(|| {})).unwrap();
    assert!(properties.busy() && properties.tabs().is_empty());
    settle(&mut properties);
    assert!(!properties.poll(), "nothing is left to apply");
    assert_eq!(properties.title(), "site — Properties");
    assert_eq!(properties.tabs()[0].kind, TabKind::General);
    assert_eq!(
        value_of(general(&properties), "props.contains").as_deref(),
        Some("2 files, 1 folder")
    );
    assert_eq!(
        value_of(general(&properties), "prop.size").as_deref(),
        Some("10 B (10 bytes)")
    );
    let text = properties.copy_all();
    assert!(
        text.starts_with("site — Properties\n\n[General]\n"),
        "{text}"
    );
    assert!(text.contains(site.to_str().unwrap()));
}

#[test]
fn a_selection_has_a_title_and_a_list() {
    let dir = tempfile::tempdir().unwrap();
    let paths = vec![file(dir.path(), "a"), file(dir.path(), "b")];
    let properties = open(paths.clone());
    assert_eq!(properties.title(), "2 items — Properties");
    assert_eq!(labelled(general(&properties), "b").as_deref(), Some("5 B"));
    assert_eq!(properties.paths(), paths);
    assert!(properties.shows(&[paths[1].clone(), paths[0].clone()]));
    assert!(!properties.shows(&paths[..1]));
}

#[test]
fn a_vanished_entry_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(vec![dir.path().join("gone")]);
    assert_eq!(notes(general(&properties)).len(), 1);
    properties.name_draft().push('x');
    assert!(!properties.can_apply(), "there is nothing to rename");
}

#[test]
fn an_untouched_or_unusable_name_cannot_be_applied() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a");
    let mut properties = open(vec![path.clone()]);
    assert!(!properties.can_apply() && properties.name_error().is_none());
    properties.apply();
    assert!(!properties.busy());
    *properties.name_draft() = "x/y".into();
    assert_eq!(properties.name_error().unwrap(), t("error.name_separator"));
    assert!(!properties.can_apply());
    properties.confirm();
    assert!(
        !properties.should_close(),
        "the name has to be corrected first"
    );
    assert!(path.exists());
}

#[test]
fn ok_without_changes_just_closes() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(vec![file(dir.path(), "a")]);
    assert!(!properties.should_close());
    properties.confirm();
    assert!(properties.should_close() && !properties.busy());
}

#[test]
fn apply_renames_and_reads_the_new_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a");
    let mut properties = open(vec![path.clone()]);
    *properties.name_draft() = "b".into();
    assert!(properties.can_apply());
    properties.apply();
    assert!(properties.busy() && !properties.can_apply());
    wait(&mut properties, |p| p.paths()[0].ends_with("b"));
    settle(&mut properties);
    assert!(!path.exists() && dir.path().join("b").exists());
    assert_eq!(properties.title(), "b — Properties");
    assert_eq!(
        value_of(general(&properties), "prop.name").as_deref(),
        Some("b")
    );
    assert!(!properties.can_apply() && !properties.should_close());
    assert!(properties.take_outcome().is_some());
    assert!(properties.take_outcome().is_none());
}

#[test]
fn ok_renames_and_then_closes() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(vec![file(dir.path(), "a")]);
    *properties.name_draft() = "b".into();
    properties.confirm();
    assert!(!properties.should_close(), "not before the rename is done");
    wait(&mut properties, Properties::should_close);
    assert!(dir.path().join("b").exists());
}

#[test]
fn ok_while_applying_closes_once_done() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(vec![file(dir.path(), "a")]);
    *properties.name_draft() = "b".into();
    properties.apply();
    properties.confirm();
    wait(&mut properties, Properties::should_close);
}

#[test]
fn a_taken_name_fails_in_the_window_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a");
    file(dir.path(), "b");
    let mut properties = open(vec![path.clone()]);
    *properties.name_draft() = "b".into();
    properties.confirm();
    wait(&mut properties, |p| p.error().is_some());
    assert_eq!(
        properties.error().unwrap(),
        crate::tr("notice.exists", &[("name", "b")])
    );
    assert!(path.exists() && !properties.should_close());
    assert!(properties.take_outcome().is_none());
    assert_eq!(properties.paths(), [path]);
    *properties.name_draft() = "c".into();
    properties.apply();
    assert_eq!(properties.error(), None);
    wait(&mut properties, |p| p.paths()[0].ends_with("c"));
    assert!(!properties.should_close(), "Apply keeps the window open");
}

#[test]
fn the_window_stays_busy_until_the_folders_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(vec![file(dir.path(), "a")]);
    properties.measured = false;
    assert!(properties.busy());
    properties.measured = true;
    properties.applying = true;
    assert!(properties.busy());
    properties.applying = false;
    assert!(!properties.busy());
}

#[test]
fn answers_of_an_older_reading_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(vec![file(dir.path(), "a")]);
    let old = properties.generation;
    properties.load();
    assert!(!properties.receive(old, super::super::Message::Measured));
    assert!(!properties.receive(
        old,
        super::super::Message::Loaded(Vec::new(), Default::default())
    ));
    assert!(properties.busy() && properties.subjects.is_none());
    settle(&mut properties);
    assert_eq!(
        value_of(general(&properties), "prop.name").as_deref(),
        Some("a")
    );
}

#[test]
fn closing_cancels_the_background_work() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(vec![file(dir.path(), "a")]);
    let first = Arc::clone(&properties.control);
    properties.load();
    assert!(first.is_cancelled());
    let second = Arc::clone(&properties.control);
    assert!(!second.is_cancelled());
    drop(properties);
    assert!(second.is_cancelled());
}

#[test]
fn a_cancelled_reading_delivers_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let reading = super::super::Reading {
        paths: vec![dir.path().to_path_buf()],
        tallies: vec![Arc::default()],
        control: Arc::default(),
    };
    reading.control.cancel();
    reading.run(|_| panic!("nothing should arrive"));
    assert_eq!(reading.tallies[0].dirs.load(Relaxed), 0);
}

#[test]
fn the_listing_follows_a_rename() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), "a");
    let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
    let mut properties = explorer.open_properties(vec![path]).unwrap();
    assert!(explorer.open_properties(Vec::new()).is_none());
    let deadline = Instant::now() + Duration::from_secs(10);
    let tick = |explorer: &mut Explorer| {
        assert!(Instant::now() < deadline, "timed out");
        explorer.poll();
        thread::sleep(Duration::from_millis(1));
    };
    while properties.busy() {
        explorer.settle_properties(&mut properties);
        tick(&mut explorer);
    }
    *properties.name_draft() = "renamed".into();
    properties.apply();
    while !explorer.settle_properties(&mut properties) {
        tick(&mut explorer);
    }
    let notice = std::iter::from_fn(|| explorer.take_notice())
        .last()
        .unwrap();
    assert_eq!(
        notice.text,
        crate::tr("notice.renamed", &[("from", "a"), ("to", "renamed")])
    );
    while explorer.entry_path(0) != Some(dir.path().join("renamed")) {
        tick(&mut explorer);
    }
}
