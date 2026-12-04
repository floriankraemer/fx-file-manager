use super::*;
use crate::state::WindowState;
use crate::tab::Tab;
use crate::tab_groups::{GroupColor, SavedGroup, TabGroup};

/// An explorer with one tab per letter, each in a folder that need not exist.
fn explorer_with(letters: &str) -> Explorer {
    let mut explorer = Explorer::new(folder('a'), || {});
    explorer.state_path = None;
    for letter in letters.chars().skip(1) {
        explorer.new_tab(folder(letter));
    }
    explorer
}

fn folder(letter: char) -> PathBuf {
    std::env::temp_dir()
        .join("fx-tab-groups")
        .join(letter.to_string())
}

fn id(explorer: &Explorer, letter: char) -> u64 {
    let path = folder(letter);
    let mut tabs = explorer.windows.iter().flat_map(|w| &w.tabs);
    tabs.find(|t| t.path() == path).unwrap().id()
}

fn letter(path: &std::path::Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

/// The current window as text: members of a group in brackets, the active tab upper case.
fn strip(explorer: &Explorer) -> String {
    let mut out = String::new();
    let mut open = None;
    for (i, tab) in explorer.tabs().iter().enumerate() {
        if tab.group() != open {
            out.push_str(if open.is_some() { "]" } else { "" });
            out.push_str(if tab.group().is_some() { "[" } else { "" });
            open = tab.group();
        }
        let name = letter(tab.path());
        let active = i == explorer.active_index();
        out.push_str(&if active { name.to_uppercase() } else { name });
    }
    out.push_str(if open.is_some() { "]" } else { "" });
    check_invariant(explorer);
    out
}

fn check_invariant(explorer: &Explorer) {
    for window in &explorer.windows {
        assert!(window.active < window.tabs.len(), "active out of range");
        let mut runs: Vec<_> = window.tabs.iter().map(Tab::group).collect();
        runs.dedup();
        let mut grouped: Vec<u64> = runs.into_iter().flatten().collect();
        grouped.sort_unstable();
        let mut known: Vec<u64> = window.groups.iter().map(|g| g.id).collect();
        known.sort_unstable();
        assert_eq!(grouped, known, "split, empty or unknown group");
    }
}

/// Puts the tabs named by `letters` into one new group.
fn group(explorer: &mut Explorer, letters: &str) -> u64 {
    let mut chars = letters.chars();
    let first = id(explorer, chars.next().unwrap());
    let group = explorer.create_group(first).unwrap();
    for letter in chars {
        let tab = id(explorer, letter);
        explorer.add_to_group(tab, group);
    }
    group
}

#[test]
fn create_group_wraps_one_tab_and_picks_an_unused_color() {
    let mut explorer = explorer_with("abc");
    let first = group(&mut explorer, "a");
    let second = group(&mut explorer, "b");
    assert_ne!(first, second);
    assert_eq!(strip(&explorer), "[a][b]C");
    let colors: Vec<_> = explorer.groups().iter().map(|g| g.color).collect();
    assert_eq!(colors, [GroupColor::Blue, GroupColor::Purple]);
    assert_eq!(explorer.create_group(999), None);
}

#[test]
fn create_group_from_a_grouped_tab_takes_it_out_without_splitting() {
    let mut explorer = explorer_with("abcd");
    group(&mut explorer, "abc");
    let b = id(&explorer, 'b');
    explorer.create_group(b).unwrap();
    assert_eq!(strip(&explorer), "[ac][b]D");
}

#[test]
fn add_to_group_appends_and_keeps_the_active_tab() {
    let mut explorer = explorer_with("abcd");
    explorer.set_active(1);
    let g = group(&mut explorer, "c");
    let (a, d) = (id(&explorer, 'a'), id(&explorer, 'd'));
    explorer.add_to_group(a, g);
    assert_eq!(strip(&explorer), "B[ca]d");
    explorer.add_to_group(d, g);
    explorer.add_to_group(d, g);
    explorer.add_to_group(d, 999);
    assert_eq!(strip(&explorer), "B[cad]");
}

#[test]
fn group_tabs_drops_one_tab_onto_another() {
    let mut explorer = explorer_with("abcd");
    let (a, b, c) = (id(&explorer, 'a'), id(&explorer, 'b'), id(&explorer, 'c'));
    assert_eq!(explorer.group_tabs(a, a), None);
    assert_eq!(explorer.group_tabs(999, a), None);
    assert!(explorer.group_tabs(a, c).is_some());
    assert_eq!(strip(&explorer), "b[cA]d");
    assert_eq!(explorer.group_tabs(b, c), None, "target already grouped");
    assert_eq!(strip(&explorer), "b[cA]d");
}

#[test]
fn group_tabs_across_windows_closes_an_emptied_source() {
    let mut explorer = explorer_with("a");
    let first = explorer.window();
    let second = explorer.open_window(folder('b'));
    let (a, b) = (id(&explorer, 'a'), id(&explorer, 'b'));
    assert!(explorer.group_tabs(a, b).is_some());
    assert_eq!(explorer.window_ids(), [second]);
    assert_ne!(explorer.window(), first);
    assert_eq!(strip(&explorer), "[bA]");
}

#[test]
fn remove_from_group_puts_the_tab_after_the_group() {
    let mut explorer = explorer_with("abcd");
    group(&mut explorer, "abc");
    explorer.set_active(1);
    let b = id(&explorer, 'b');
    explorer.remove_from_group(b);
    assert_eq!(strip(&explorer), "[ac]Bd");
    explorer.remove_from_group(b);
    assert_eq!(strip(&explorer), "[ac]Bd");
    for letter in ['c', 'a'] {
        let tab = id(&explorer, letter);
        explorer.remove_from_group(tab);
    }
    assert_eq!(strip(&explorer), "acBd");
    assert!(explorer.groups().is_empty(), "empty group pruned");
}

#[test]
fn rename_recolor_collapse_and_ungroup() {
    let mut explorer = explorer_with("abc");
    let g = group(&mut explorer, "ab");
    explorer.session_dirty = false;
    explorer.rename_group(g, "Work ".to_owned());
    assert!(std::mem::take(&mut explorer.session_dirty));
    explorer.set_group_color(g, GroupColor::Red);
    assert!(std::mem::take(&mut explorer.session_dirty));
    explorer.toggle_group_collapsed(g);
    assert!(std::mem::take(&mut explorer.session_dirty));
    let expected = TabGroup {
        id: g,
        name: "Work ".to_owned(),
        color: GroupColor::Red,
        collapsed: true,
    };
    assert_eq!(explorer.groups(), [expected]);
    explorer.ungroup(g);
    assert!(explorer.session_dirty);
    assert_eq!(strip(&explorer), "abC");
    assert!(explorer.groups().is_empty());
}

#[test]
fn collapsed_members_are_hidden_except_the_active_tab() {
    let mut explorer = explorer_with("abc");
    let g = group(&mut explorer, "ab");
    explorer.set_active(1);
    assert!(!explorer.tab_hidden(0));
    explorer.toggle_group_collapsed(g);
    assert!(explorer.tab_hidden(0));
    assert!(!explorer.tab_hidden(1), "active");
    assert!(!explorer.tab_hidden(2), "ungrouped");
    assert!(!explorer.tab_hidden(9));
}

#[test]
fn delete_group_removes_its_tabs_and_keeps_the_active_one() {
    let mut explorer = explorer_with("abcd");
    let g = group(&mut explorer, "bc");
    explorer.delete_group(g);
    assert_eq!(strip(&explorer), "aD");
}

#[test]
fn delete_group_holding_every_tab_leaves_a_fresh_one() {
    let mut explorer = explorer_with("ab");
    let g = group(&mut explorer, "ab");
    let old = [id(&explorer, 'a'), id(&explorer, 'b')];
    explorer.delete_group(g);
    assert_eq!(strip(&explorer), "B");
    assert!(!old.contains(&explorer.active().id()));
    assert_eq!(explorer.active().group(), None);
    assert!(explorer.active().generation() > 0, "loading");
}

#[test]
fn new_tab_in_group_goes_after_the_last_member() {
    let mut explorer = explorer_with("abc");
    let g = group(&mut explorer, "ab");
    explorer.new_tab_in_group(g);
    explorer.new_tab_in_group(999);
    assert_eq!(strip(&explorer), "[abC]c");
    assert!(explorer.active().generation() > 0, "loading");
}

#[test]
fn closing_the_last_member_prunes_the_group() {
    let mut explorer = explorer_with("ab");
    group(&mut explorer, "a");
    explorer.close_tab(0);
    assert_eq!(strip(&explorer), "B");
    assert!(explorer.groups().is_empty());
}

#[test]
fn move_tab_joins_and_leaves_groups() {
    let mut explorer = explorer_with("abcd");
    let g = group(&mut explorer, "bc");
    let (window, a) = (explorer.window(), id(&explorer, 'a'));
    explorer.move_tab(a, window, 2, Some(g));
    assert_eq!(strip(&explorer), "[bAc]d");
    explorer.move_tab(a, window, 4, None);
    assert_eq!(strip(&explorer), "[bc]dA");
}

#[test]
fn move_tab_repairs_inconsistent_drops() {
    let mut explorer = explorer_with("abcde");
    let g = group(&mut explorer, "bcd");
    let window = explorer.window();
    let (a, e) = (id(&explorer, 'a'), id(&explorer, 'e'));
    explorer.move_tab(e, window, 2, None);
    assert_eq!(strip(&explorer), "a[bcd]E", "never splits a group");
    explorer.move_tab(a, window, 5, Some(g));
    assert_eq!(strip(&explorer), "[bcdA]e", "stays with its group");
    explorer.move_tab(e, window, 0, Some(999));
    assert_eq!(strip(&explorer), "E[bcda]", "unknown group");
}

#[test]
fn move_tab_keeps_the_group_of_its_only_member() {
    let mut explorer = explorer_with("abcd");
    let g = group(&mut explorer, "a");
    group(&mut explorer, "cd");
    let (window, a) = (explorer.window(), id(&explorer, 'a'));
    explorer.move_tab(a, window, 3, Some(g));
    assert_eq!(strip(&explorer), "b[cd][A]");
    assert_eq!(explorer.groups().len(), 2);
}

#[test]
fn move_tab_to_another_window_ignores_a_foreign_group() {
    let mut explorer = explorer_with("ab");
    let g = group(&mut explorer, "a");
    let second = explorer.open_window(folder('c'));
    let a = id(&explorer, 'a');
    explorer.move_tab(a, second, 0, Some(g));
    assert_eq!(strip(&explorer), "B");
    assert!(explorer.groups().is_empty());
    explorer.set_window(second);
    assert_eq!(strip(&explorer), "Ac");
}

#[test]
fn move_group_within_a_window_keeps_the_active_tab() {
    let mut explorer = explorer_with("abcde");
    let g = group(&mut explorer, "bc");
    let window = explorer.window();
    explorer.set_active(3);
    explorer.session_dirty = false;
    explorer.move_group(g, window, 5);
    assert!(explorer.session_dirty);
    assert_eq!(strip(&explorer), "aDe[bc]");
    explorer.set_active(3);
    explorer.move_group(g, window, 0);
    assert_eq!(strip(&explorer), "[Bc]ade");
    explorer.move_group(g, window, 1);
    assert_eq!(strip(&explorer), "[Bc]ade", "onto itself");
    explorer.move_group(g, window, 99);
    assert_eq!(strip(&explorer), "ade[Bc]");
}

#[test]
fn move_group_never_splits_another_group() {
    let mut explorer = explorer_with("abcde");
    let first = group(&mut explorer, "ab");
    group(&mut explorer, "cd");
    let window = explorer.window();
    explorer.move_group(first, window, 3);
    assert_eq!(strip(&explorer), "[cd][ab]E");
}

#[test]
fn move_group_to_another_window_takes_the_active_member_along() {
    let mut explorer = explorer_with("abc");
    let g = group(&mut explorer, "ab");
    let first = explorer.window();
    let second = explorer.open_window(folder('d'));
    explorer.set_active(1);
    explorer.move_group(g, second, 1);
    assert_eq!(strip(&explorer), "C");
    assert!(explorer.groups().is_empty());
    explorer.set_window(second);
    assert_eq!(strip(&explorer), "d[aB]");
    explorer.set_active(0);
    explorer.move_group(g, first, 0);
    assert_eq!(strip(&explorer), "D");
    explorer.set_window(first);
    assert_eq!(strip(&explorer), "[ab]C", "target keeps its active tab");
}

#[test]
fn move_group_closes_an_emptied_source_window() {
    let mut explorer = explorer_with("ab");
    let g = group(&mut explorer, "ab");
    let second = explorer.open_window(folder('c'));
    explorer.move_group(g, second, 0);
    explorer.move_group(999, second, 0);
    explorer.move_group(g, 999, 0);
    assert_eq!(explorer.window_ids(), [second]);
    assert_eq!(strip(&explorer), "[aB]c");
}

#[test]
fn move_group_to_new_window_returns_its_id() {
    let mut explorer = explorer_with("abc");
    let g = group(&mut explorer, "ab");
    let first = explorer.window();
    let second = explorer.move_group_to_new_window(g).unwrap();
    assert_eq!(explorer.window_ids(), [first, second]);
    assert_eq!(explorer.window(), first);
    assert_eq!(strip(&explorer), "C");
    explorer.set_window(second);
    assert_eq!(strip(&explorer), "[Ab]");
    assert!(explorer.active().generation() > 0, "loading");
    assert_eq!(explorer.move_group_to_new_window(999), None);
}

#[test]
fn cycle_tab_skips_hidden_tabs_and_wraps() {
    let mut explorer = explorer_with("abcd");
    let g = group(&mut explorer, "bc");
    explorer.toggle_group_collapsed(g);
    explorer.set_active(0);
    explorer.cycle_tab(1);
    assert_eq!(strip(&explorer), "a[bc]D");
    explorer.cycle_tab(1);
    assert_eq!(strip(&explorer), "A[bc]d");
    explorer.cycle_tab(-1);
    assert_eq!(strip(&explorer), "a[bc]D");
    explorer.set_active(2);
    explorer.cycle_tab(-1);
    assert_eq!(strip(&explorer), "A[bc]d", "leaving a collapsed group");
}

fn state_of(path: &std::path::Path) -> Explorer {
    Explorer::with_state(
        None,
        folder('z'),
        Settings::default(),
        State::load_from(path),
        Some(path.to_path_buf()),
        || {},
    )
}

/// A state file with the tabs a to d in one window, followed by `groups`.
fn state_file(dir: &std::path::Path, groups: &str) -> PathBuf {
    state_file_with(dir, "abcd".chars().map(folder).collect(), groups)
}

fn state_file_with(dir: &std::path::Path, tabs: Vec<PathBuf>, groups: &str) -> PathBuf {
    let state = State {
        windows: vec![WindowState {
            tabs: tabs.into_iter().map(Into::into).collect(),
            ..WindowState::default()
        }],
        ..State::default()
    };
    let path = dir.join("state.toml");
    state.save_to(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let kept = text.lines().filter(|line| !line.ends_with("groups = []"));
    let kept: String = kept.map(|line| format!("{line}\n")).collect();
    std::fs::write(&path, kept + groups).unwrap();
    path
}

#[test]
fn open_groups_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.toml");
    let mut explorer = explorer_with("abcd");
    explorer.state_path = Some(path.clone());
    let g = group(&mut explorer, "bc");
    explorer.rename_group(g, "Work".to_owned());
    explorer.set_group_color(g, GroupColor::Cyan);
    explorer.toggle_group_collapsed(g);
    explorer.save_session();

    let restored = state_of(&path);
    assert_eq!(strip(&restored), "a[bc]D");
    let [group] = restored.groups() else {
        panic!("one group")
    };
    assert_eq!(group.name, "Work");
    assert_eq!(group.color, GroupColor::Cyan);
    assert!(group.collapsed);
}

#[test]
fn hand_edited_groups_never_spoil_the_state_file() {
    let dir = tempfile::tempdir().unwrap();
    let entry = |body: &str| format!("[[windows.groups]]\n{body}\n");
    let groups = [
        entry("first = 0\nlen = 2\ncolor = \"mauve\"\nname = \"kept\""),
        entry("first = 1\nlen = 2\nname = \"overlap\""),
        entry("first = 3\nlen = 2\nname = \"too long\""),
        entry("first = 2\nlen = 0\nname = \"empty\""),
        entry("first = -1\nlen = 1\nname = \"negative\""),
        entry("first = 9223372036854775807\nlen = 9223372036854775807"),
        entry("first = 3\nlen = 1\ncolor = 7"),
    ];
    let path = state_file(dir.path(), &groups.concat());
    let restored = state_of(&path);
    assert_eq!(strip(&restored), "[Ab]c[d]");
    let loaded: Vec<_> = restored
        .groups()
        .iter()
        .map(|g| (g.name.as_str(), g.color))
        .collect();
    assert_eq!(loaded, [("kept", GroupColor::Gray), ("", GroupColor::Gray)]);
    assert!(!dir.path().join("state.toml.corrupt").exists());
}

#[test]
fn groups_of_the_wrong_type_are_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let path = state_file(dir.path(), "groups = \"none\"\n");
    assert_eq!(state_of(&path).tabs().len(), 4);
    assert!(!dir.path().join("state.toml.corrupt").exists());
}

#[test]
fn a_missing_tab_folder_prunes_its_group() {
    let dir = tempfile::tempdir().unwrap();
    // Only the grouped tab's folder is missing: which of several missing tabs survives is a race.
    let tabs: Vec<_> = ["a", "b", "c", "d"].map(|n| dir.path().join(n)).into();
    for tab in tabs.iter().filter(|t| !t.ends_with("b")) {
        std::fs::create_dir(tab).unwrap();
    }
    let path = state_file_with(
        dir.path(),
        tabs,
        "[[windows.groups]]\nfirst = 1\nlen = 1\ncolor = \"red\"\n",
    );
    let mut explorer = state_of(&path);
    assert_eq!(explorer.groups().len(), 1);
    super::tests::wait_tab_checks(&mut explorer);
    assert!(explorer.groups().is_empty());
    check_invariant(&explorer);
}

#[test]
fn save_and_close_then_reopen_a_group() {
    let mut explorer = explorer_with("abcd");
    let g = group(&mut explorer, "bc");
    explorer.rename_group(g, "Work".to_owned());
    explorer.set_group_color(g, GroupColor::Green);
    explorer.toggle_group_collapsed(g);
    explorer.session_dirty = false;
    explorer.save_and_close_group(g);
    explorer.save_and_close_group(999);
    assert!(std::mem::take(&mut explorer.session_dirty));
    assert_eq!(strip(&explorer), "aD");
    let saved = SavedGroup {
        name: "Work".to_owned(),
        color: GroupColor::Green,
        tabs: vec![folder('b').into(), folder('c').into()],
    };
    assert_eq!(explorer.saved_groups(), [saved]);

    explorer.reopen_saved_group(7);
    explorer.reopen_saved_group(0);
    assert!(explorer.session_dirty);
    assert_eq!(strip(&explorer), "ad[Bc]");
    assert!(explorer.saved_groups().is_empty());
    let [reopened] = explorer.groups() else {
        panic!("one group")
    };
    assert_eq!(reopened.name, "Work");
    assert_eq!(reopened.color, GroupColor::Green);
    assert!(!reopened.collapsed);
    assert!(explorer.active().generation() > 0, "loading");
    assert_eq!(explorer.tabs()[3].generation(), 0, "loaded on first use");
}

#[test]
fn save_and_close_of_every_tab_leaves_a_fresh_one() {
    let mut explorer = explorer_with("ab");
    let g = group(&mut explorer, "ab");
    explorer.save_and_close_group(g);
    assert_eq!(strip(&explorer), "B");
    assert_eq!(explorer.saved_groups()[0].tabs.len(), 2);
}

#[test]
fn delete_saved_group_forgets_it() {
    let mut explorer = explorer_with("abc");
    for letter in ["a", "b"] {
        let g = group(&mut explorer, letter);
        explorer.save_and_close_group(g);
    }
    explorer.session_dirty = false;
    explorer.delete_saved_group(9);
    assert!(!explorer.session_dirty);
    explorer.delete_saved_group(0);
    assert!(explorer.session_dirty);
    assert_eq!(explorer.saved_groups()[0].tabs, [folder('b')]);
}

#[test]
fn saved_groups_persist_without_session_restore() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.toml");
    let mut explorer = explorer_with("ab");
    explorer.settings.restore_session = false;
    explorer.state_path = Some(path.clone());
    let g = group(&mut explorer, "a");
    explorer.save_and_close_group(g);
    explorer.save_session();

    let state = State::load_from(&path);
    assert!(state.windows.is_empty());
    assert_eq!(state.saved_groups, explorer.saved_groups());
    assert_eq!(state_of(&path).saved_groups(), explorer.saved_groups());
}

#[test]
fn bad_saved_groups_are_dropped_without_spoiling_the_state_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = state_file(
        dir.path(),
        "[[saved_groups]]\ncolor = \"mauve\"\ntabs = [\"/x\"]\n\
         [[saved_groups]]\nname = \"no tabs\"\n\
         [[saved_groups]]\ntabs = 4\n",
    );
    let explorer = state_of(&path);
    let [saved] = explorer.saved_groups() else {
        panic!("one saved group")
    };
    assert_eq!(saved.color, GroupColor::Gray);
    assert_eq!(explorer.tabs().len(), 4);
    assert!(!dir.path().join("state.toml.corrupt").exists());
}

#[test]
fn closing_the_active_tab_passes_over_collapsed_neighbors() {
    let mut explorer = explorer_with("abcd");
    let middle = group(&mut explorer, "bc");
    explorer.toggle_group_collapsed(middle);
    explorer.set_active(0);
    explorer.close_tab(0);
    assert_eq!(strip(&explorer), "[bc]D");
    explorer.new_tab(folder('e'));
    explorer.set_active(2);
    explorer.close_tab(3);
    explorer.close_tab(2);
    // Nothing visible to the right: go left, past the group, or into it when it is all there is.
    assert_eq!(strip(&explorer), "[bC]");
}

#[test]
fn cancel_group_restores_the_previous_membership() {
    let mut explorer = explorer_with("abcd");
    let old = group(&mut explorer, "bc");
    explorer.rename_group(old, "Work".to_owned());
    explorer.toggle_group_collapsed(old);
    let record = explorer.groups()[0].clone();
    // The first member stays in place, the second moves behind the old group.
    for member in ['b', 'c'] {
        let new = explorer.create_group(id(&explorer, member)).unwrap();
        explorer.cancel_group(new);
        assert_eq!(strip(&explorer), "a[bc]D");
        assert_eq!(explorer.groups(), std::slice::from_ref(&record));
    }
    let new = explorer.create_group(id(&explorer, 'a')).unwrap();
    explorer.cancel_group(new);
    assert_eq!(strip(&explorer), "a[bc]D");
}

#[test]
fn cancel_group_brings_back_a_group_that_lost_its_only_member() {
    let mut explorer = explorer_with("abc");
    let old = group(&mut explorer, "b");
    explorer.rename_group(old, "Solo".to_owned());
    explorer.set_group_color(old, GroupColor::Red);
    explorer.toggle_group_collapsed(old);
    let record = explorer.groups()[0].clone();
    let new = explorer.create_group(id(&explorer, 'b')).unwrap();
    explorer.cancel_group(new);
    assert_eq!(strip(&explorer), "a[b]C");
    assert_eq!(explorer.groups(), [record]);
    // A second cancel, or one of a group not made by `create_group`, only ungroups.
    explorer.cancel_group(old);
    assert_eq!(strip(&explorer), "abC");
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf8_never_stops_the_state_from_being_saved() {
    use std::os::unix::ffi::OsStrExt;
    let odd = std::env::temp_dir().join(std::ffi::OsStr::from_bytes(b"fx-\xff"));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.toml");
    let mut explorer = explorer_with("ab");
    explorer.new_tab(odd.clone());
    explorer.new_tab(folder('c'));
    let odd_tab = explorer.tabs()[2].id();
    let group = group(&mut explorer, "bc");
    explorer.add_to_group(odd_tab, group);
    explorer.set_active(3);
    explorer.state_path = Some(path.clone());
    explorer.toggle_bookmark(odd.clone());
    explorer.save_session();
    let saved = State::load_from(&path);
    let window = &saved.windows[0];
    assert_eq!(window.tabs, ['a', 'b', 'c'].map(folder));
    // The unsaved tab was active; its neighbor takes over, and the group closes up around it.
    assert_eq!(window.active_tab, 2);
    assert_eq!((window.groups[0].first, window.groups[0].len), (1, 2));
    assert!(saved.bookmarks.is_empty());

    explorer.save_and_close_group(group);
    assert_eq!(explorer.tabs().len(), 2);
    assert_eq!(explorer.tabs()[1].path(), odd);
    assert_eq!(explorer.tabs()[1].group(), Some(group));
    assert_eq!(explorer.saved_groups()[0].tabs, [folder('b'), folder('c')]);
    explorer.save_session();
    assert_eq!(State::load_from(&path).saved_groups.len(), 1);

    // Nothing to save: the group stays as it is.
    explorer.save_and_close_group(group);
    assert_eq!(explorer.tabs().len(), 2);
    assert_eq!(explorer.saved_groups().len(), 1);
}
