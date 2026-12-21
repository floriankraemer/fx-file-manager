use super::*;
use crate::bulk_rename::test_support::{chain, rep};
use crate::bulk_rename::{Rule, Step};
use crate::{ArchiveFormat, Level, LoadState, Settings};
use std::ffi::OsString;
use std::fs;
use std::thread;
use std::time::{Duration, Instant};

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

fn wait(explorer: &mut Explorer) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while explorer.busy() || matches!(explorer.active().state(), LoadState::Loading) {
        assert!(Instant::now() < deadline, "explorer did not settle");
        explorer.poll();
        thread::sleep(Duration::from_millis(1));
    }
}

fn explorer_in(root: &Path, settings: Settings) -> Explorer {
    let mut explorer = Explorer::with_settings(root.to_path_buf(), settings, || {});
    wait(&mut explorer);
    explorer
}

fn tree(files: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, name).unwrap();
    }
    dir
}

fn finish(session: &mut Session) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while session.walking().is_some() || session.reading().is_some() {
        assert!(Instant::now() < deadline, "session did not settle");
        session.poll();
        thread::sleep(Duration::from_millis(1));
    }
    session.poll();
}

fn open_all(root: &Path, settings: Settings) -> Session {
    let mut explorer = explorer_in(root, settings);
    explorer.active_mut().select_all();
    let mut session = Session::open(&explorer, Arc::new(|| {})).unwrap();
    finish(&mut session);
    session
}

fn prefix(session: &mut Session) {
    session.edit_chain(|c| {
        *c = chain(vec![Rule::Insert {
            text: "x_".to_owned(),
            at: crate::bulk_rename::InsertAt::Start,
        }]);
        true
    });
    session.poll();
}

fn item_names(session: &Session) -> Vec<String> {
    let mut names: Vec<String> = session
        .items()
        .iter()
        .map(|i| {
            session
                .relative(&i.path)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    names.sort();
    names
}

#[test]
fn open_needs_a_selection() {
    let dir = tree(&["a"]);
    let mut explorer = explorer_in(dir.path(), Settings::default());
    explorer.active_mut().select(None);
    assert!(Session::open(&explorer, Arc::new(|| {})).is_none());
}

#[test]
fn open_is_refused_inside_an_archive() {
    let dir = tree(&["one.txt"]);
    let mut explorer = explorer_in(dir.path(), Settings::default());
    let source = vec![dir.path().join("one.txt")];
    explorer.compress(
        dir.path(),
        source,
        "data",
        ArchiveFormat::Zip,
        Level::Normal,
    );
    wait(&mut explorer);
    explorer.refresh();
    wait(&mut explorer);
    let tab = explorer.active();
    let row = (0..tab.order().len())
        .find(|&row| {
            explorer
                .entry_path(row)
                .is_some_and(|p| p.ends_with("data.zip"))
        })
        .unwrap();
    explorer.activate(row);
    wait(&mut explorer);
    explorer.active_mut().select_all();
    assert!(explorer.active_archive().is_some());
    assert!(!explorer.selection_items().is_empty());
    assert!(Session::open(&explorer, Arc::new(|| {})).is_none());
}

#[test]
fn open_restores_the_saved_chain_and_order() {
    let dir = tree(&["a.txt"]);
    let mut settings = Settings::default();
    settings.bulk_rename.last = chain(vec![rep("a", "b", "")]);
    settings.bulk_rename.order = Order::Name;
    settings.bulk_rename.restart_per_folder = true;
    let s = open_all(dir.path(), settings);
    assert_eq!(s.chain(), &chain(vec![rep("a", "b", "")]));
    assert_eq!(s.scope().order, Order::Name);
    assert!(s.scope().restart_per_folder);
    assert!(s.ready());
    assert_eq!(
        s.renames(),
        [(dir.path().join("a.txt"), dir.path().join("b.txt"))]
    );
}

#[test]
fn a_clash_blocks_the_rename_until_the_item_is_skipped() {
    let dir = tree(&["a.txt", "b.txt", "x_b.txt"]);
    let mut explorer = explorer_in(dir.path(), Settings::default());
    explorer.active_mut().click(0, false, false);
    explorer.active_mut().click(1, true, false);
    let mut s = Session::open(&explorer, Arc::new(|| {})).unwrap();
    finish(&mut s);
    prefix(&mut s);

    let counts = s.counts();
    assert_eq!((counts.all, counts.changed, counts.problems), (2, 2, 1));
    assert_eq!(s.renamable(), 1);
    assert!(!s.ready());
    assert_eq!(s.row_count(PreviewTab::All), 2);
    assert_eq!(s.row_count(PreviewTab::Changed), 2);
    assert_eq!(s.row_count(PreviewTab::Problems), 1);
    let clash = s.row_at(PreviewTab::Problems, 0);
    assert_eq!(s.plan().items[clash].status, Status::Exists);
    assert_eq!(s.row_at(PreviewTab::All, 1), 1);
    assert_eq!(s.row_at(PreviewTab::Changed, 1), 1);

    skipping_unblocks(&mut s, clash);
}

fn skipping_unblocks(s: &mut Session, clash: usize) {
    s.toggle_skip(clash);
    assert!(s.poll());
    assert_eq!(s.plan().items[clash].status, Status::Skipped);
    assert!(s.ready());
    assert_eq!(s.renamable(), 1);
    assert_eq!(s.row_count(PreviewTab::Problems), 0);

    s.toggle_skip(clash);
    s.poll();
    assert!(!s.ready());

    s.toggle_skip(99);
    assert!(!s.poll());
}

#[test]
fn a_bad_pattern_is_reported_and_reset_clears_it() {
    let dir = tree(&["a.txt"]);
    let mut s = open_all(dir.path(), Settings::default());
    s.edit_chain(|c| {
        c.steps.push(Step::new(rep("(", "", "r")));
        true
    });
    s.poll();
    assert_eq!(s.error().map(|e| e.step), Some(0));
    assert_eq!(s.plan().items[0].status, Status::BadPattern);
    assert!(!s.ready());

    s.reset();
    s.poll();
    assert!(s.error().is_none());
    assert_eq!(s.chain(), &Chain::default());
}

#[test]
fn presets_are_forgotten_once_the_chain_is_edited() {
    let dir = tree(&["a.txt"]);
    let mut s = open_all(dir.path(), Settings::default());
    let preset = Preset::new("Photos", &chain(vec![rep("a", "b", "")]));
    s.apply_preset(&preset);
    s.poll();
    assert_eq!(s.preset(), Some("Photos"));
    assert_eq!(s.plan().items[0].to_name, "b.txt");

    s.edit_chain(|_| false);
    assert_eq!(s.preset(), Some("Photos"));
    s.edit_chain(|_| true);
    assert_eq!(s.preset(), None);

    s.set_preset("Mine");
    assert_eq!(s.preset(), Some("Mine"));
    s.forget_preset();
    assert_eq!(s.preset(), None);
}

#[test]
fn store_remembers_the_chain_and_counter_options() {
    let dir = tree(&["a.txt"]);
    let mut s = open_all(dir.path(), Settings::default());
    prefix(&mut s);
    s.edit_scope(|scope| {
        scope.order = Order::Name;
        scope.restart_per_folder = true;
    });
    let mut stored = BulkRenameSettings::default();
    s.store(&mut stored);
    assert_eq!(&stored.last, s.chain());
    assert_eq!(stored.order, Order::Name);
    assert!(stored.restart_per_folder);
}

#[test]
fn widening_the_scope_walks_the_folders_again() {
    let dir = tree(&["d/f.txt", "d/.hidden", "z.txt"]);
    let mut s = open_all(dir.path(), Settings::default());
    assert_eq!(item_names(&s), ["d", "z.txt"]);
    assert!(!s.truncated());
    let first = s.generation();

    s.edit_scope(|_| {});
    assert!(s.walking().is_none());

    s.edit_scope(|scope| {
        scope.include_contents = true;
        scope.filter = KindFilter::Files;
    });
    assert!(s.walking().is_some());
    assert!(!s.ready());
    finish(&mut s);
    assert_eq!(item_names(&s), ["d/f.txt", "z.txt"]);
    assert!(s.generation() > first);
}

#[test]
fn ordering_by_date_reads_the_metadata_once() {
    let dir = tree(&["a.txt", "b.txt"]);
    let mut s = open_all(dir.path(), Settings::default());
    let path = dir.path().join("a.txt");
    assert!(s.meta(&path).is_none());

    s.edit_scope(|scope| scope.order = Order::Date);
    assert_eq!(s.reading().map(|(_, total)| total), Some(2));
    finish(&mut s);
    assert!(s.meta(&path).is_some_and(|m| m.modified.is_some()));

    s.edit_scope(|scope| scope.order = Order::AsListed);
    s.edit_scope(|scope| scope.order = Order::Date);
    assert!(s.reading().is_none());
}
