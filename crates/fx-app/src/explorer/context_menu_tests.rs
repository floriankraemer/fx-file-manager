use super::*;
use crate::context_menu::{MenuNode, Selection};
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

fn entry(label: &str) -> String {
    format!("[[context_menu]]\nlabel = '{label}'\ncommand = ['x']\n")
}

/// An explorer whose settings file and drop-ins live below `config`.
fn explorer(folder: &Path, config: &Path) -> Explorer {
    let mut explorer = Explorer::new(folder.to_path_buf(), || {});
    explorer.settings_path = Some(config.join("settings.toml"));
    explorer.reload_context_menu_if_changed();
    tests::settle(&mut explorer);
    explorer
}

fn labels(explorer: &Explorer) -> Vec<&str> {
    let entries = explorer.menu_entries().iter();
    entries.map(|l| l.entry.label.as_str()).collect()
}

fn drop_in(config: &Path, name: &str, text: &str) {
    let dir = config.join("context-menu.d");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(name), text).unwrap();
}

fn files_in(dir: &Path) -> usize {
    fs::read_dir(dir).unwrap().count()
}

#[test]
fn drop_ins_follow_the_settings_in_name_order() {
    let (folder, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let config = config.path();
    fs::write(config.join("settings.toml"), entry("main")).unwrap();
    drop_in(config, "b.toml", &entry("b"));
    drop_in(
        config,
        "a.toml",
        &(entry("a") + "[[context_menu]]\nlabel = 'bad'\n"),
    );
    drop_in(config, "c.toml", "not toml [");
    drop_in(config, "ignored.txt", &entry("ignored"));
    let explorer = explorer(folder.path(), config);
    assert_eq!(labels(&explorer), ["main", "a", "b"]);
    assert_eq!(
        explorer.menu_entries()[1].drop_in.as_deref(),
        Some("a.toml")
    );
    let warned: Vec<_> = explorer
        .menu_warnings()
        .iter()
        .map(|w| (w.file.as_str(), w.entry))
        .collect();
    assert_eq!(warned, [("a.toml", Some(2)), ("c.toml", None)]);
    assert!(explorer.menu_warnings()[0].message().contains("a.toml"));
}

#[test]
fn changed_files_are_read_again_without_touching_other_settings() {
    let (folder, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let config = config.path();
    let file = config.join("settings.toml");
    fs::write(&file, entry("one")).unwrap();
    let mut explorer = explorer(folder.path(), config);
    assert!(!explorer.reload_context_menu_if_changed());
    let hidden = explorer.settings().show_hidden;

    let edited = format!(
        "show_hidden = {}\n{}{}",
        !hidden,
        entry("one"),
        entry("two")
    );
    fs::write(&file, edited).unwrap();
    assert!(explorer.reload_context_menu_if_changed());
    assert_eq!(labels(&explorer), ["one", "two"]);
    assert_eq!(explorer.settings().show_hidden, hidden);

    drop_in(config, "d.toml", &entry("drop"));
    assert!(explorer.reload_context_menu_if_changed());
    assert_eq!(labels(&explorer), ["one", "two", "drop"]);
    fs::remove_file(config.join("context-menu.d/d.toml")).unwrap();
    assert!(explorer.reload_context_menu_if_changed());
    assert_eq!(labels(&explorer), ["one", "two"]);

    fs::write(&file, "show_hidden = false\n").unwrap();
    assert!(explorer.reload_context_menu_if_changed());
    assert!(labels(&explorer).is_empty());
}

#[test]
fn saving_over_an_unparsable_file_backs_it_up_first() {
    let (folder, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let file = config.path().join("settings.toml");
    fs::write(&file, entry("main")).unwrap();
    let mut explorer = explorer(folder.path(), config.path());
    // Broken while fx runs, without any focus event.
    let broken = "theme = 'mine'\n[[context_menu]\n";
    fs::write(&file, broken).unwrap();
    let mut settings = explorer.settings().clone();
    settings.show_hidden = !settings.show_hidden;
    explorer.set_settings(settings);
    let backup = config.path().join("settings.toml.corrupt");
    assert_eq!(fs::read_to_string(&backup).unwrap(), broken);
    let notice = explorer.take_notice().expect("a notice");
    assert!(
        notice.text.contains("settings.toml.corrupt"),
        "{}",
        notice.text
    );
    explorer.set_settings(explorer.settings().clone());
    assert_eq!(fs::read_to_string(&backup).unwrap(), broken);
    assert!(explorer.take_notice().is_none());
}

#[test]
fn a_file_that_does_not_parse_keeps_its_entries_and_stays_in_place() {
    let (folder, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let config = config.path();
    let file = config.join("settings.toml");
    fs::write(&file, entry("main")).unwrap();
    drop_in(config, "d.toml", &entry("drop"));
    let mut explorer = explorer(folder.path(), config);

    fs::write(&file, "[[context_menu]\n").unwrap();
    drop_in(config, "d.toml", "label = ");
    assert!(explorer.reload_context_menu_if_changed());
    assert_eq!(labels(&explorer), ["main", "drop"]);
    assert_eq!(explorer.menu_warnings().len(), 2);
    assert_eq!(fs::read_to_string(&file).unwrap(), "[[context_menu]\n");
    assert_eq!(files_in(config), 2);
    assert_eq!(files_in(&config.join("context-menu.d")), 1);

    explorer.set_settings(explorer.settings().clone());
    assert_eq!(
        explorer.menu_warnings().len(),
        1,
        "the drop-in is still broken"
    );
}

fn waited(command: &str, extra: &str) -> String {
    format!("[[context_menu]]\nlabel = 'run'\ncommand = [{command}]\n{extra}\n")
}

#[test]
fn a_failing_entry_posts_a_notice() {
    let (folder, config) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let text = waited("'fx-no-such-program'", "match = { kind = ['background'] }");
    fs::write(config.path().join("settings.toml"), text).unwrap();
    let mut explorer = explorer(folder.path(), config.path());
    let selection = explorer.menu_selection_background().unwrap();
    let nodes = explorer.custom_menu(&selection);
    let [MenuNode::Entry { index, .. }] = nodes[..] else {
        panic!("{nodes:?}");
    };
    explorer.run_menu_entry(index, &selection);
    let deadline = Instant::now() + Duration::from_secs(10);
    let notice = loop {
        explorer.poll();
        if let Some(notice) = explorer.take_notice() {
            break notice;
        }
        assert!(Instant::now() < deadline, "no notice");
        thread::sleep(Duration::from_millis(5));
    };
    assert!(notice.text.contains("run"), "{}", notice.text);
}

fn wait_for_file(path: &Path) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !path.exists() {
        assert!(
            Instant::now() < deadline,
            "{} did not appear",
            path.display()
        );
        thread::sleep(Duration::from_millis(5));
    }
    fs::read_to_string(path).unwrap()
}

fn run_on_file(folder: &Path, name: &std::ffi::OsStr, entry: &str) {
    let config = tempfile::tempdir().unwrap();
    fs::write(config.path().join("settings.toml"), entry).unwrap();
    let mut explorer = explorer(folder, config.path());
    let selection = Selection {
        folder: folder.to_path_buf(),
        items: vec![crate::bulk_rename::Item {
            path: folder.join(name),
            is_dir: false,
        }],
    };
    explorer.run_menu_entry(0, &selection);
}

#[test]
fn a_script_runs_in_the_folder_with_the_values_in_its_environment() {
    let folder = tempfile::tempdir().unwrap();
    let script = if cfg!(windows) {
        "'set FX_> out.tmp && move out.tmp out.txt'"
    } else {
        "\"env | grep ^FX_ > out.tmp; mv out.tmp out.txt\""
    };
    run_on_file(
        folder.path(),
        "a b.txt".as_ref(),
        &waited(script, "shell = true"),
    );
    let out = wait_for_file(&folder.path().join("out.txt"));
    let path = folder.path().join("a b.txt");
    for line in [
        format!("FX_PATH={}", path.display()),
        format!("FX_PATHS={}", path.display()),
        format!("FX_DIR={}", folder.path().display()),
        "FX_NAME=a b.txt".to_owned(),
        "FX_STEM=a b".to_owned(),
    ] {
        assert!(out.lines().any(|l| l == line), "{line} not in {out}");
    }
}

#[cfg(unix)]
#[test]
fn a_program_receives_odd_names_unchanged() {
    use std::os::unix::ffi::OsStrExt;
    let folder = tempfile::tempdir().unwrap();
    let name = std::ffi::OsStr::from_bytes(b"-it's \"odd\" \xff $(x)");
    let text = waited(
        "'/bin/sh', '-c', '''printf %s \"$1\" > out.tmp; mv out.tmp out''', 'sh', '{name}'",
        "",
    );
    run_on_file(folder.path(), name, &text);
    let out = folder.path().join("out");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !out.exists() {
        assert!(Instant::now() < deadline, "the program did not run");
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(fs::read(out).unwrap(), name.as_bytes());
}

#[test]
fn custom_entries_are_offered_for_local_folders_only() {
    let folder = tempfile::tempdir().unwrap();
    let explorer = Explorer::new(folder.path().to_path_buf(), || {});
    let chosen = explorer.menu_selection_folder(folder.path()).unwrap();
    assert_eq!(chosen.items[0].path, folder.path());
    assert!(chosen.items[0].is_dir);
    let archive = folder.path().join("a.zip");
    fs::write(&archive, b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0").unwrap();
    assert!(explorer.menu_selection_folder(&archive).is_none());
    assert!(
        explorer
            .menu_selection_folder(Path::new("sftp://server/dir"))
            .is_none()
    );
}
