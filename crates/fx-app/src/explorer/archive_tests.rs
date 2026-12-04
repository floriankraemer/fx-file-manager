use super::tests::{row_of, settle};
use super::*;
use crate::ops::{Notice, NoticeKind};
use crate::state::{Bookmark, WindowState};
use crate::tab::LoadState;
use crate::{ArchiveFormat, ArchiveSettings, ClipboardFiles, Level, t};
use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

thread_local! {
    static OPENED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

fn record_open(path: &Path) -> std::io::Result<()> {
    OPENED.with_borrow_mut(|opened| opened.push(path.to_path_buf()));
    Ok(())
}

fn explorer_in(root: &Path) -> Explorer {
    let mut explorer = Explorer::new(root.to_path_buf(), || {});
    explorer.settings_path = None;
    explorer.system_open = record_open;
    settle(&mut explorer);
    explorer
}

fn notices(explorer: &mut Explorer) -> Vec<Notice> {
    std::iter::from_fn(|| explorer.take_notice()).collect()
}

fn names(explorer: &Explorer) -> Vec<String> {
    let tab = explorer.active();
    (0..tab.order().len())
        .map(|row| tab.name_at(row).unwrap().to_string_lossy().into_owned())
        .collect()
}

fn paths(explorer: &Explorer, rows: &[usize]) -> Vec<PathBuf> {
    rows.iter()
        .map(|&row| explorer.entry_path(row).unwrap())
        .collect()
}

fn go(explorer: &mut Explorer, path: PathBuf) {
    explorer.navigate(path);
    settle(explorer);
}

/// A folder holding `data.zip` with `one.txt` and `sub/two.txt`, made by the explorer itself.
fn fixture() -> (tempfile::TempDir, Explorer) {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::write(src.join("one.txt"), "one").unwrap();
    fs::write(src.join("sub/two.txt"), "two").unwrap();
    let mut explorer = explorer_in(&src);
    let rows = [row_of(&explorer, "one.txt"), row_of(&explorer, "sub")];
    explorer.compress(
        &src,
        paths(&explorer, &rows),
        "data",
        ArchiveFormat::Zip,
        Level::Normal,
    );
    settle(&mut explorer);
    fs::rename(src.join("data.zip"), dir.path().join("data.zip")).unwrap();
    fs::remove_dir_all(&src).unwrap();
    go(&mut explorer, dir.path().to_path_buf());
    notices(&mut explorer);
    (dir, explorer)
}

fn enter_archive(explorer: &mut Explorer) {
    explorer.activate(row_of(explorer, "data.zip"));
    settle(explorer);
}

#[test]
fn archives_are_browsed_like_folders() {
    let (dir, mut explorer) = fixture();
    let archive = dir.path().join("data.zip");
    assert!(explorer.is_archive_row(row_of(&explorer, "data.zip")));
    assert_eq!(explorer.active_archive(), None);

    enter_archive(&mut explorer);
    assert_eq!(explorer.active().path(), archive);
    assert_eq!(explorer.active_archive(), Some(archive.as_path()));
    assert_eq!(names(&explorer), ["sub", "one.txt"]);
    assert_eq!(explorer.thumb_key(1, 128), None);

    explorer.activate(0);
    settle(&mut explorer);
    assert_eq!(names(&explorer), ["two.txt"]);
    explorer.up();
    settle(&mut explorer);
    assert_eq!(explorer.active().path(), archive);
    explorer.back();
    settle(&mut explorer);
    assert_eq!(explorer.active().path(), archive.join("sub"));

    explorer.tree_reveal(&archive.join("sub"), &[dir.path().to_path_buf()]);
    assert!(!explorer.tree().expanded.contains(&archive));

    go(&mut explorer, dir.path().to_path_buf());
    explorer.open_in_new_tab(row_of(&explorer, "data.zip"));
    settle(&mut explorer);
    assert_eq!(explorer.tabs().len(), 2);
    assert_eq!(explorer.active().path(), archive);
}

#[test]
fn nothing_changes_an_archive() {
    let (dir, mut explorer) = fixture();
    let outside = dir.path().join("outside.txt");
    fs::write(&outside, "x").unwrap();
    enter_archive(&mut explorer);
    let row = row_of(&explorer, "one.txt");
    let read_only = t("notice.archive_read_only");
    let unavailable = t("notice.archive_unavailable");
    let archive = explorer.active().path().to_path_buf();
    let inside = explorer.entry_path(row).unwrap();
    let mut refused = |act: &dyn Fn(&mut Explorer), text: &str| {
        act(&mut explorer);
        let got = notices(&mut explorer);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].text, text);
        assert!(!explorer.busy() && !explorer.has_transfers());
    };
    refused(&|e| e.delete(&[row], true), read_only);
    refused(&|e| e.rename(row, "new"), read_only);
    refused(&|e| e.create_folder("new"), read_only);
    refused(&|e| e.copy_to_clipboard(&[row], true), read_only);
    refused(
        &|e| e.drop_into(vec![outside.clone()], &archive, true),
        read_only,
    );
    refused(&|e| e.compress_to_zip(&[row]), read_only);
    refused(
        &|e| assert!(matches!(e.request_search("one"), SearchStart::Started)),
        unavailable,
    );
    refused(
        &|e| assert!(e.open_properties(vec![inside.clone()]).is_none()),
        unavailable,
    );
    refused(&|e| e.open_with(row), unavailable);

    // Pasting into an archive keeps the clipboard for a place that takes it.
    explorer.copy_to_clipboard(&[row], false);
    explorer.paste(None);
    assert_eq!(notices(&mut explorer)[0].text, read_only);
    assert!(explorer.can_paste());
    assert!(outside.exists() && dir.path().join("data.zip").exists());
}

#[test]
fn extracting_an_archive_file_never_overwrites() {
    let (dir, mut explorer) = fixture();
    let root = dir.path();
    fs::write(root.join("one.txt"), "mine").unwrap();
    go(&mut explorer, root.to_path_buf());
    explorer.refresh();
    settle(&mut explorer);
    let row = row_of(&explorer, "data.zip");

    explorer.extract_here(&[row]);
    settle(&mut explorer);
    assert_eq!(fs::read_to_string(root.join("one.txt")).unwrap(), "mine");
    assert_eq!(fs::read_to_string(root.join("one (2).txt")).unwrap(), "one");
    assert!(root.join("sub/two.txt").exists());
    assert_eq!(notices(&mut explorer)[0].text, "Extracted data.zip");

    let row = row_of(&explorer, "data.zip");
    explorer.extract_to_folder(&[row]);
    settle(&mut explorer);
    assert!(root.join("data/sub/two.txt").exists());
    assert!(names(&explorer).contains(&"data".to_owned()));
}

#[test]
fn a_selection_inside_an_archive_extracts_next_to_it() {
    let (dir, mut explorer) = fixture();
    let root = dir.path();
    enter_archive(&mut explorer);
    explorer.activate(row_of(&explorer, "sub"));
    settle(&mut explorer);

    explorer.extract_here(&[0]);
    settle(&mut explorer);
    assert_eq!(fs::read_to_string(root.join("two.txt")).unwrap(), "two");
    assert!(!root.join("one.txt").exists());

    // No selection means the whole archive, wherever in it the tab is.
    explorer.extract_to_folder(&[]);
    settle(&mut explorer);
    assert!(root.join("data/one.txt").exists());
    assert!(root.join("data/sub/two.txt").exists());
}

#[test]
fn pasting_or_dropping_out_of_an_archive_extracts() {
    let (dir, mut explorer) = fixture();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    enter_archive(&mut explorer);
    let archive = explorer.active().path().to_path_buf();

    explorer.copy_to_clipboard(&[row_of(&explorer, "sub")], false);
    explorer.paste(Some(out.clone()));
    // A move is a copy here: the archive stays as it is.
    explorer.drop_into(vec![archive.join("one.txt")], &out, false);
    settle(&mut explorer);
    assert!(out.join("sub/two.txt").exists());
    assert!(out.join("one.txt").exists());
    assert_eq!(names(&explorer), ["sub", "one.txt"]);
}

#[test]
fn compressing_selects_the_new_archive_and_keeps_old_ones() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("report.txt"), "r").unwrap();
    fs::write(dir.path().join("report.zip"), "old").unwrap();
    let mut explorer = explorer_in(dir.path());
    let row = row_of(&explorer, "report.txt");
    assert_eq!(explorer.default_archive_stem(&[row]), "report");
    assert_eq!(explorer.quick_zip_name(&[row]), "report (2).zip");
    assert!(explorer.archive_name_taken("report.zip"));

    explorer.compress(
        dir.path(),
        paths(&explorer, &[row]),
        "report",
        ArchiveFormat::Zip,
        Level::Best,
    );
    assert_eq!(
        notices(&mut explorer)[0].text,
        "An item named report.zip already exists"
    );
    explorer.compress(
        dir.path(),
        paths(&explorer, &[row]),
        "a/b",
        ArchiveFormat::Zip,
        Level::Best,
    );
    assert_eq!(notices(&mut explorer)[0].kind, NoticeKind::Error);
    assert!(!explorer.has_transfers());

    explorer.compress_to_zip(&[row]);
    settle(&mut explorer);
    let selected = explorer.active().selection();
    assert_eq!(names(&explorer)[selected[0]], "report (2).zip");
    assert_eq!(notices(&mut explorer)[0].text, "Created report (2).zip");
    assert_eq!(fs::read(dir.path().join("report.zip")).unwrap(), b"old");

    let row = row_of(&explorer, "report.txt");
    explorer.compress(
        dir.path(),
        paths(&explorer, &[row]),
        "t",
        ArchiveFormat::TarGz,
        Level::Fast,
    );
    settle(&mut explorer);
    assert!(dir.path().join("t.tar.gz").exists());

    let rows = [
        row_of(&explorer, "report.txt"),
        row_of(&explorer, "t.tar.gz"),
    ];
    let folder = dir.path().file_name().unwrap().to_string_lossy();
    assert_eq!(explorer.default_archive_stem(&rows), folder);
}

#[test]
fn a_file_in_an_archive_opens_from_a_private_copy() {
    let (_dir, mut explorer) = fixture();
    enter_archive(&mut explorer);
    explorer.activate(row_of(&explorer, "one.txt"));
    settle(&mut explorer);
    let opened = OPENED.take();
    assert_eq!(opened.len(), 1);
    assert_eq!(fs::read_to_string(&opened[0]).unwrap(), "one");
    let folder = opened[0].parent().unwrap();
    assert!(folder.starts_with(std::env::temp_dir()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
    assert!(notices(&mut explorer).is_empty());
    // Edits would not reach the archive, so the copy does not accept them.
    assert!(fs::metadata(&opened[0]).unwrap().permissions().readonly());
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_system_handler_is_still_offered_for_archives() {
    let (dir, mut explorer) = fixture();
    explorer.open_in_system(row_of(&explorer, "data.zip"));
    assert_eq!(OPENED.take(), [dir.path().join("data.zip")]);
}

#[test]
fn limits_come_from_the_settings_and_are_named() {
    let (dir, mut explorer) = fixture();
    let mut settings = explorer.settings().clone();
    settings.archive = ArchiveSettings {
        max_entries: 1,
        ..ArchiveSettings::default()
    };
    explorer.set_settings(settings);
    settle(&mut explorer);
    explorer.extract_to_folder(&[row_of(&explorer, "data.zip")]);
    settle(&mut explorer);
    let notice = notices(&mut explorer).pop().unwrap();
    assert_eq!(notice.kind, NoticeKind::Error);
    assert!(notice.text.contains("max_entries"), "{}", notice.text);
    assert!(!dir.path().join("data").exists());
    assert_eq!(
        explorer.transfers().len(),
        1,
        "the report stays in the panel"
    );
}

#[test]
fn session_and_bookmarks_accept_archive_locations() {
    let (dir, _) = fixture();
    let inside = dir.path().join("data.zip/sub");
    let gone = dir.path().join("data.zip/nope");
    let state = State {
        windows: vec![WindowState {
            tabs: vec![inside.clone().into(), gone.clone().into()],
            ..WindowState::default()
        }],
        bookmarks: [&inside, &gone]
            .map(|path| Bookmark {
                label: "b".to_owned(),
                path: path.clone().into(),
            })
            .to_vec(),
        ..State::default()
    };
    let mut explorer = Explorer::with_state(
        None,
        dir.path().to_path_buf(),
        Settings::default(),
        state,
        None,
        || {},
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let unchecked = |e: &Explorer| (0..2).any(|i| e.bookmark_available(i).is_none());
    while explorer.pending_tab_checks > 0 || unchecked(&explorer) {
        assert!(Instant::now() < deadline, "checks did not finish");
        explorer.poll();
        thread::sleep(Duration::from_millis(1));
    }
    let paths: Vec<_> = explorer.tabs().iter().map(|t| t.path()).collect();
    assert_eq!(paths, [inside.as_path()]);
    assert_eq!(explorer.bookmark_available(0), Some(true));
    assert_eq!(explorer.bookmark_available(1), Some(false));
}

#[test]
fn what_the_tab_shows_decides_without_asking_the_disk() {
    let (dir, mut explorer) = fixture();
    enter_archive(&mut explorer);
    let row = row_of(&explorer, "one.txt");
    let path = explorer.entry_path(row).unwrap();
    fs::remove_file(dir.path().join("data.zip")).unwrap();
    let read_only = t("notice.archive_read_only");

    explorer.delete(&[row], true);
    explorer.delete_paths(vec![path], true);
    explorer.copy_to_clipboard(&[row], true);
    explorer.rename(row, "new");
    let texts: Vec<_> = notices(&mut explorer).into_iter().map(|n| n.text).collect();
    assert_eq!(texts, [read_only; 4]);
}

#[test]
fn an_archive_bookmark_only_needs_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("broken.zip");
    fs::write(&archive, "not read until opened").unwrap();
    let mut explorer = explorer_in(dir.path());
    explorer.add_bookmark(archive);
    let deadline = Instant::now() + Duration::from_secs(10);
    while explorer.bookmark_available(0).is_none() {
        assert!(Instant::now() < deadline, "the check did not finish");
        explorer.poll();
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(explorer.bookmark_available(0), Some(true));
}

#[test]
fn the_entry_limit_also_applies_to_browsing() {
    let (_dir, mut explorer) = fixture();
    let mut settings = explorer.settings().clone();
    settings.archive.max_entries = 1;
    explorer.set_settings(settings);
    settle(&mut explorer);
    enter_archive(&mut explorer);
    let LoadState::Failed(error) = explorer.active().state() else {
        panic!("listed beyond the limit");
    };
    assert!(error.contains("max_entries"), "{error}");
}

#[test]
fn a_changed_archive_is_listed_again() {
    let (dir, mut explorer) = fixture();
    enter_archive(&mut explorer);
    explorer.activate(row_of(&explorer, "sub"));
    settle(&mut explorer);
    fs::write(dir.path().join("three.txt"), "3").unwrap();
    let mut other = explorer_in(dir.path());
    other.compress(
        dir.path(),
        vec![dir.path().join("three.txt")],
        "next",
        ArchiveFormat::Zip,
        Level::Store,
    );
    settle(&mut other);
    fs::rename(dir.path().join("next.zip"), dir.path().join("data.zip")).unwrap();

    go(&mut explorer, dir.path().join("data.zip"));
    assert_eq!(names(&explorer), ["three.txt"]);
    // The mtime check of a folder inside the archive follows the archive file.
    let LoadState::Loaded(view) = explorer.active().state() else {
        panic!("not loaded");
    };
    let modified = fs::metadata(dir.path().join("data.zip"))
        .unwrap()
        .modified();
    assert_eq!(view.mtime, modified.ok());
    assert_eq!(
        super::loading::dir_mtime(&dir.path().join("data.zip/sub")),
        view.mtime
    );
}

struct SharedClipboard(std::rc::Rc<RefCell<ClipboardFiles>>);

impl crate::SystemClipboard for SharedClipboard {
    fn read(&mut self) -> ClipboardFiles {
        self.0.borrow().clone()
    }

    fn write(&mut self, files: &ClipboardFiles) {
        *self.0.borrow_mut() = files.clone();
    }

    fn clear(&mut self) {
        *self.0.borrow_mut() = ClipboardFiles::default();
    }
}

#[test]
fn copies_from_an_archive_stay_out_of_the_system_clipboard() {
    let (dir, mut explorer) = fixture();
    let older = ClipboardFiles {
        paths: vec![PathBuf::from("older")],
        cut: false,
    };
    let system = std::rc::Rc::new(RefCell::new(older));
    explorer.set_system_clipboard(Box::new(SharedClipboard(system.clone())));
    go(&mut explorer, dir.path().join("data.zip"));
    let row = row_of(&explorer, "one.txt");

    explorer.copy_to_clipboard(&[row], false);

    assert!(system.borrow().paths.is_empty());
    assert!(explorer.can_paste());
}

#[test]
fn a_tree_folder_is_zipped_next_to_itself() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("docs");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("a.txt"), "a").unwrap();
    fs::write(dir.path().join("docs.zip"), "old").unwrap();
    let mut explorer = explorer_in(&folder);

    assert_eq!(explorer.quick_zip_name_of(&folder), "docs (2).zip");
    explorer.compress_path_to_zip(&folder);
    settle(&mut explorer);

    assert!(dir.path().join("docs (2).zip").exists());
    assert_eq!(fs::read(dir.path().join("docs.zip")).unwrap(), b"old");
}
