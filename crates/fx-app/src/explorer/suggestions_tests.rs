use super::tests::{settle, wait_for};
use super::*;
use crate::path_input::{PathSuggestions, SuggestionCaption};
use crate::tab::LoadState;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

fn tree(folders: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for folder in folders {
        fs::create_dir_all(dir.path().join(folder)).unwrap();
    }
    dir
}

fn explorer_in(root: &Path, state: State, state_path: Option<PathBuf>) -> Explorer {
    let mut explorer = Explorer::with_state(
        Some(root.to_path_buf()),
        root.to_path_buf(),
        Settings {
            restore_session: false,
            ..Settings::default()
        },
        state,
        state_path,
        || {},
    );
    settle(&mut explorer);
    explorer
}

fn go(explorer: &mut Explorer, path: &Path) {
    explorer.navigate(path.to_path_buf());
    settle(explorer);
}

/// Asks until the folder behind the answer has been read.
fn suggest(explorer: &mut Explorer, typed: Option<&str>) -> Arc<PathSuggestions> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let answer = explorer.path_suggestions(typed);
        if !answer.loading {
            return answer;
        }
        assert!(Instant::now() < deadline, "suggestions did not arrive");
        explorer.poll();
        thread::sleep(Duration::from_millis(1));
    }
}

fn names(answer: &PathSuggestions) -> Vec<&str> {
    answer.rows.iter().map(|row| row.name.as_str()).collect()
}

#[test]
fn visits_are_recorded_newest_first_and_survive_a_restart() {
    let t = tree(&["a", "b"]);
    let (root, a, b) = (t.path(), t.path().join("a"), t.path().join("b"));
    let file = root.join("state.toml");
    let mut explorer = explorer_in(root, State::default(), Some(file.clone()));
    go(&mut explorer, &a);
    go(&mut explorer, &b);
    assert_eq!(
        explorer.state.recent,
        [b.clone(), a.clone(), root.to_path_buf()]
    );

    explorer.back();
    settle(&mut explorer);
    assert_eq!(explorer.state.recent[0], a);
    explorer.forward();
    settle(&mut explorer);
    assert_eq!(explorer.state.recent[0], b);
    explorer.up();
    settle(&mut explorer);
    assert_eq!(explorer.state.recent[0], root.to_path_buf());
    explorer.new_tab(a.clone());
    settle(&mut explorer);
    assert_eq!(explorer.state.recent[0], a);

    explorer.save_session();
    assert_eq!(State::load_from(&file).recent, explorer.state.recent);
}

#[test]
fn a_visit_marks_the_state_for_saving_only_when_the_list_changes() {
    let t = tree(&["a"]);
    let mut explorer = explorer_in(t.path(), State::default(), None);
    explorer.session_dirty = false;
    explorer.record_recent(t.path().to_path_buf());
    assert!(!explorer.session_dirty);
    explorer.record_recent(t.path().join("a"));
    assert!(explorer.session_dirty);
}

#[test]
fn a_folder_painted_from_the_preload_is_a_visit_even_when_left_at_once() {
    let t = tree(&["a"]);
    let (root, a) = (t.path().to_path_buf(), t.path().join("a"));
    let mut explorer = explorer_in(&root, State::default(), None);
    wait_for(&mut explorer, "preload", |e| {
        !e.windows[0].preloaded.is_empty()
    });

    explorer.navigate(a.clone());
    assert!(matches!(explorer.active().state(), LoadState::Loaded(_)));
    go(&mut explorer, &root);

    assert_eq!(explorer.state.recent, [root, a]);
}

#[test]
fn failed_loads_and_reloads_are_not_recorded() {
    let t = tree(&["a"]);
    let root = t.path().to_path_buf();
    let mut explorer = explorer_in(&root, State::default(), None);
    go(&mut explorer, &root.join("missing"));
    assert_eq!(explorer.state.recent, std::slice::from_ref(&root));

    // The folder appearing later and being refreshed is not a visit.
    fs::create_dir(root.join("missing")).unwrap();
    explorer.refresh();
    settle(&mut explorer);
    assert_eq!(explorer.state.recent, std::slice::from_ref(&root));

    go(&mut explorer, &root.join("a"));
    explorer.state.recent = vec![root.clone().into()];
    explorer.refresh();
    settle(&mut explorer);
    explorer.revalidate();
    settle(&mut explorer);
    assert_eq!(explorer.state.recent, [root]);
}

#[test]
fn the_fallback_folder_of_a_start_without_session_is_not_a_visit() {
    let t = tree(&[]);
    let mut explorer = Explorer::with_state(
        None,
        t.path().to_path_buf(),
        Settings::default(),
        State::default(),
        None,
        || {},
    );
    settle(&mut explorer);
    assert!(explorer.state.recent.is_empty());
}

#[test]
fn untouched_text_offers_recent_folders_without_the_current_one() {
    let t = tree(&["a", "b"]);
    let (a, b) = (t.path().join("a"), t.path().join("b"));
    let mut explorer = explorer_in(t.path(), State::default(), None);
    go(&mut explorer, &a);
    go(&mut explorer, &b);
    let answer = suggest(&mut explorer, None);
    assert_eq!(answer.caption, SuggestionCaption::Recent);
    let paths: Vec<&Path> = answer.rows.iter().map(|row| row.path.as_path()).collect();
    assert_eq!(paths, [a.as_path(), t.path()]);
}

#[test]
fn without_history_untouched_and_emptied_text_list_the_current_folder() {
    let t = tree(&["b", "A", ".hidden"]);
    fs::write(t.path().join("file.txt"), "").unwrap();
    fs::write(t.path().join("c.zip"), "").unwrap();
    #[cfg(windows)]
    super::tests::hide(&t.path().join(".hidden"));
    let mut explorer = explorer_in(t.path(), State::default(), None);
    let caption = SuggestionCaption::FolderIn(t.path().to_path_buf());
    for typed in [None, Some("")] {
        let answer = suggest(&mut explorer, typed);
        assert_eq!(answer.caption, caption);
        assert_eq!(names(&answer), ["A", "b", "c.zip"], "{typed:?}");
    }
    explorer.active_mut().set_show_hidden(true);
    let answer = suggest(&mut explorer, Some(""));
    assert_eq!(names(&answer), [".hidden", "A", "b", "c.zip"]);
}

#[test]
fn typing_lists_the_typed_folder_ranked_with_recent_first() {
    let t = tree(&["sub/data", "sub/delta", "sub/old-de", "other"]);
    let sub = t.path().join("sub");
    let mut explorer = explorer_in(t.path(), State::default(), None);
    go(&mut explorer, &sub.join("delta"));
    go(&mut explorer, t.path());
    let answer = suggest(&mut explorer, Some("sub/D"));
    assert_eq!(answer.caption, SuggestionCaption::FolderIn(sub.clone()));
    assert_eq!(names(&answer), ["delta", "data", "old-de"]);
    assert!(answer.rows[0].is_recent && !answer.rows[1].is_recent);
    assert_eq!(answer.rows[0].matched, Some(0..1));

    let absolute = format!("\"{}\"", sub.join("da").display());
    assert_eq!(names(&suggest(&mut explorer, Some(&absolute))), ["data"]);
    assert!(suggest(&mut explorer, Some("nope/x")).rows.is_empty());
}

#[cfg(unix)]
#[test]
fn symlinks_count_only_when_they_lead_to_a_folder_or_archive() {
    use std::os::unix::fs::symlink;
    let t = tree(&["real"]);
    let root = t.path();
    fs::write(root.join("file"), "").unwrap();
    symlink(root.join("real"), root.join("to-folder")).unwrap();
    symlink(root.join("file"), root.join("to-file")).unwrap();
    symlink(root.join("file"), root.join("to-file.zip")).unwrap();
    symlink(root.join("gone"), root.join("broken.zip")).unwrap();
    let mut explorer = explorer_in(root, State::default(), None);
    let answer = suggest(&mut explorer, Some(""));
    assert_eq!(names(&answer), ["real", "to-file.zip", "to-folder"]);
}

#[test]
fn the_answer_is_reused_until_something_changes_and_the_folder_is_read_once() {
    let t = tree(&["one"]);
    let mut explorer = explorer_in(t.path(), State::default(), None);
    let first = suggest(&mut explorer, Some(""));
    assert!(Arc::ptr_eq(&first, &explorer.path_suggestions(Some(""))));

    // Cached for the session: a folder made meanwhile shows only after it ends.
    fs::create_dir(t.path().join("two")).unwrap();
    assert_eq!(
        names(&suggest(&mut explorer, Some("o"))),
        ["one", "two"][..1]
    );
    assert_eq!(names(&suggest(&mut explorer, Some("t"))), [""; 0]);
    explorer.end_path_suggestions();
    assert_eq!(names(&suggest(&mut explorer, Some("t"))), ["two"]);
}

#[test]
fn listings_of_an_ended_session_are_dropped() {
    let t = tree(&["a"]);
    let mut explorer = explorer_in(t.path(), State::default(), None);
    assert!(explorer.path_suggestions(Some("")).loading);
    explorer.end_path_suggestions();
    // Give the old read time to report before polling.
    thread::sleep(Duration::from_millis(200));
    assert!(!explorer.apply_suggestion_listings());
    assert!(explorer.suggest.folders.is_empty());
}

#[test]
fn typed_paths_navigate_relative_to_the_current_folder() {
    let t = tree(&["a/b"]);
    let mut explorer = explorer_in(t.path(), State::default(), None);
    explorer.navigate_input(" \"a/b\" ");
    settle(&mut explorer);
    assert_eq!(explorer.active().path(), t.path().join("a").join("b"));
    explorer.navigate_input("..");
    settle(&mut explorer);
    assert_eq!(explorer.active().path(), t.path().join("a"));
    explorer.navigate_input("  ");
    assert_eq!(explorer.active().path(), t.path().join("a"));
}
