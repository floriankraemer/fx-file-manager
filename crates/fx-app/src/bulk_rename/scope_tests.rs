use super::{Item, KindFilter, ScopeWalker};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// `A/{b.txt, c/d.txt, .hid}` and `f.txt`.
fn tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("A/c")).unwrap();
    fs::write(root.join("A/b.txt"), b"").unwrap();
    fs::write(root.join("A/c/d.txt"), b"").unwrap();
    write_hidden(&root.join("A/.hid"));
    fs::write(root.join("f.txt"), b"").unwrap();
    dir
}

/// A dot name is hidden on Unix; Windows also needs the hidden attribute.
fn write_hidden(path: &Path) {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::attributes(&mut options, FILE_ATTRIBUTE_HIDDEN);
    options.open(path).unwrap();
}

#[cfg(windows)]
const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;

fn item(root: &Path, rel: &str, is_dir: bool) -> Item {
    Item {
        path: root.join(rel),
        is_dir,
    }
}

fn selection(root: &Path) -> Vec<Item> {
    vec![item(root, "A", true), item(root, "f.txt", false)]
}

fn walk(selection: Vec<Item>, contents: bool, filter: KindFilter, hidden: bool) -> Vec<Item> {
    let mut walker = ScopeWalker::start(selection, contents, filter, hidden, Arc::new(|| {}));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(items) = walker.poll() {
            return items;
        }
        assert!(Instant::now() < deadline, "the walk did not finish in time");
        thread::sleep(Duration::from_millis(1));
    }
}

fn rel(root: &Path, items: &[Item]) -> Vec<String> {
    items
        .iter()
        .map(|i| {
            let path = i.path.strip_prefix(root).unwrap();
            path.to_string_lossy().replace('\\', "/")
        })
        .collect()
}

#[test]
fn folders_come_before_their_contents_in_natural_order() {
    let dir = tree();
    let items = walk(selection(dir.path()), true, KindFilter::Both, false);
    assert_eq!(
        rel(dir.path(), &items),
        ["A", "A/b.txt", "A/c", "A/c/d.txt", "f.txt"]
    );
    assert!(items[0].is_dir && items[2].is_dir && !items[1].is_dir);
}

#[test]
fn the_filter_keeps_files_or_folders() {
    let dir = tree();
    let files = walk(selection(dir.path()), true, KindFilter::Files, false);
    assert_eq!(rel(dir.path(), &files), ["A/b.txt", "A/c/d.txt", "f.txt"]);
    let folders = walk(selection(dir.path()), true, KindFilter::Folders, false);
    assert_eq!(rel(dir.path(), &folders), ["A", "A/c"]);
}

#[test]
fn hidden_entries_are_listed_only_when_shown() {
    let dir = tree();
    let hidden = walk(selection(dir.path()), true, KindFilter::Both, true);
    let names = rel(dir.path(), &hidden);
    assert!(names.contains(&"A/.hid".to_owned()), "{names:?}");
    assert_eq!(names.len(), 6);
}

#[test]
fn a_selected_item_inside_a_selected_folder_is_listed_once() {
    let dir = tree();
    let selected = vec![
        item(dir.path(), "A", true),
        item(dir.path(), "A/b.txt", false),
    ];
    let items = walk(selected, true, KindFilter::Both, false);
    let mut names = rel(dir.path(), &items);
    assert_eq!(names.len(), 4);
    names.sort();
    names.dedup();
    assert_eq!(names, ["A", "A/b.txt", "A/c", "A/c/d.txt"]);
}

#[test]
fn without_contents_only_the_filtered_selection_comes_back_at_once() {
    let dir = tree();
    let mut walker = ScopeWalker::start(
        selection(dir.path()),
        false,
        KindFilter::Files,
        false,
        Arc::new(|| {}),
    );
    let items = walker.poll().unwrap();
    assert_eq!(rel(dir.path(), &items), ["f.txt"]);
    assert!(walker.poll().is_none());
    assert!(!walker.truncated());
}

#[cfg(unix)]
#[test]
fn a_symlinked_folder_is_listed_but_not_followed() {
    let dir = tree();
    let root = dir.path();
    fs::create_dir(root.join("L")).unwrap();
    std::os::unix::fs::symlink(root.join("A"), root.join("L/link")).unwrap();
    let items = walk(vec![item(root, "L", true)], true, KindFilter::Both, false);
    assert_eq!(rel(root, &items), ["L", "L/link"]);
    assert!(!items[1].is_dir);
}

#[test]
fn an_empty_selected_folder_yields_just_itself() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("e")).unwrap();
    let items = walk(
        vec![item(dir.path(), "e", true)],
        true,
        KindFilter::Both,
        false,
    );
    assert_eq!(rel(dir.path(), &items), ["e"]);
}

#[test]
fn the_walk_reports_every_name_per_folder_including_hidden_ones() {
    let dir = tree();
    let root = dir.path();
    let mut walker = ScopeWalker::start(
        selection(root),
        true,
        KindFilter::Both,
        false,
        Arc::new(|| {}),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while walker.poll().is_none() {
        assert!(Instant::now() < deadline, "the walk did not finish in time");
        thread::sleep(Duration::from_millis(1));
    }
    let names = walker.take_names();
    let in_a = &names[&root.join("A")];
    assert!(
        [".hid", "b.txt", "c"]
            .iter()
            .all(|n| in_a.contains(std::ffi::OsStr::new(n)))
    );
    assert!(names[&root.join("A/c")].contains(std::ffi::OsStr::new("d.txt")));
}
