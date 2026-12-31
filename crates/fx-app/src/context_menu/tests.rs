use super::model::stored_entries;
use super::problem::Problem;
use super::*;
use crate::bulk_rename::Item;
use crate::i18n::Language;
use crate::settings::Settings;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

fn parse(toml: &str) -> Vec<StoredEntry> {
    let mut table: toml::Table = toml::from_str(toml).unwrap();
    stored_entries(table.remove("context_menu").unwrap())
}

fn entry(body: &str) -> MenuEntry {
    let stored = parse(&format!("[[context_menu]]\nlabel = 'l'\n{body}"));
    match &stored[0] {
        StoredEntry::Valid(entry) => entry.clone(),
        broken => panic!("broken: {:?}", broken.problem()),
    }
}

fn problem(body: &str) -> Problem {
    parse(&format!("[[context_menu]]\n{body}"))[0]
        .problem()
        .unwrap_or_else(|| panic!("valid: {body}"))
}

fn root() -> PathBuf {
    std::env::temp_dir()
}

fn selection(files: &[&str], dirs: &[&str]) -> Selection {
    let item = |name: &&str, is_dir| Item {
        path: root().join(name),
        is_dir,
    };
    let files = files.iter().map(|n| item(n, false));
    Selection {
        folder: root(),
        items: files.chain(dirs.iter().map(|n| item(n, true))).collect(),
    }
}

fn fits(body: &str, selection: &Selection) -> bool {
    let loaded = [LoadedEntry {
        entry: entry(&format!("command = ['x']\n{body}")),
        drop_in: None,
    }];
    entries_for(&loaded, selection).count() == 1
}

#[test]
fn kind_defaults_to_files_and_folders() {
    let (file, dir, empty) = (
        selection(&["a"], &[]),
        selection(&[], &["d"]),
        selection(&[], &[]),
    );
    assert!(fits("", &file) && fits("", &dir) && !fits("", &empty));
    let background = "match = { kind = ['background'] }";
    assert!(fits(background, &empty) && !fits(background, &file));
    let dirs = "match = { kind = ['dir'] }";
    assert!(fits(dirs, &dir) && !fits(dirs, &file));
    assert!(!fits(dirs, &selection(&["a"], &["d"])));
}

#[test]
fn ext_and_glob_must_fit_every_item() {
    let ext = "match = { ext = ['rs', '.tar.gz'] }";
    assert!(fits(ext, &selection(&["a.rs", "b.tar.gz"], &[])));
    assert!(!fits(ext, &selection(&["a.rs", "b.txt"], &[])));
    assert!(!fits(ext, &selection(&[".rs"], &[])));
    assert!(!fits(ext, &selection(&["ars"], &[])));
    let glob = "match = { glob = 'ma*.rs' }";
    assert!(fits(glob, &selection(&["main.rs"], &[])));
    assert!(!fits(glob, &selection(&["main.rs", "lib.rs"], &[])));
}

#[test]
fn name_filters_ignore_case_only_on_windows_and_macos() {
    let ignores = cfg!(any(windows, target_os = "macos"));
    let upper = selection(&["MAIN.RS"], &[]);
    assert_eq!(fits("match = { ext = ['rs'] }", &upper), ignores);
    assert_eq!(fits("match = { glob = 'main.*' }", &upper), ignores);
}

#[test]
fn count_limits_the_number_of_items() {
    let (one, two) = (selection(&["a"], &[]), selection(&["a", "b"], &[]));
    let only_one = "match = { count = 'one' }";
    assert!(fits(only_one, &one) && !fits(only_one, &two));
    let many = "match = { count = 'many' }";
    assert!(!fits(many, &one) && fits(many, &two));
    assert!(fits("", &one) && fits("", &two));
}

#[test]
fn os_restricts_the_systems() {
    let current = match Os::current() {
        Os::Linux => "linux",
        Os::Windows => "windows",
        Os::Macos => "macos",
    };
    let other = if cfg!(windows) { "linux" } else { "windows" };
    let file = selection(&["a"], &[]);
    assert!(fits(&format!("match = {{ os = ['{current}'] }}"), &file));
    assert!(!fits(&format!("match = {{ os = ['{other}'] }}"), &file));
}

#[test]
fn grouped_entries_gather_where_the_group_first_appears() {
    let loaded: Vec<LoadedEntry> = ["group = 'g'", "", "group = 'g'"]
        .iter()
        .map(|body| LoadedEntry {
            entry: entry(&format!("command = ['x']\n{body}")),
            drop_in: None,
        })
        .collect();
    let tree = menu_tree(&loaded, &selection(&["a"], &[]));
    assert_eq!(tree.len(), 2);
    let MenuNode::Group { label, entries } = &tree[0] else {
        panic!("{tree:?}");
    };
    assert_eq!((label.as_str(), entries.len()), ("g", 2));
    assert!(matches!(tree[1], MenuNode::Entry { index: 1, .. }));
}

#[test]
fn labels_and_icons_fall_back() {
    let plain =
        entry("command = ['x']\nicon = 'nope'\n[context_menu.labels]\nde = 'D'\nzh-CN = 'Z'");
    assert_eq!(plain.display_label(Language::De), "D");
    assert_eq!(plain.display_label(Language::Zh), "Z");
    assert_eq!(plain.display_label(Language::Fr), "l");
    assert_eq!(plain.icon_name(), DEFAULT_MENU_ICON);
    assert_eq!(entry("command = ['x']\nicon = 'code'").icon_name(), "code");
}

fn argv(command: &str, selection: &Selection) -> Vec<Vec<OsString>> {
    let entry = entry(&format!("command = {command}"));
    expand(&entry, selection)
        .into_iter()
        .map(|i| i.argv)
        .collect()
}

fn os(items: &[&std::ffi::OsStr]) -> Vec<OsString> {
    items.iter().map(|&s| s.to_owned()).collect()
}

#[test]
fn odd_names_stay_single_unchanged_arguments() {
    let names = ["a b.txt", "it's \"q\".txt", "-rf", "{dir}", "$(x);&|%PATH%"];
    let chosen = selection(&names, &[]);
    let paths = &argv("['p', '--', '{paths}']", &chosen)[0];
    assert_eq!(paths.len(), 2 + names.len());
    for (item, arg) in chosen.items.iter().zip(&paths[2..]) {
        assert_eq!(arg, item.path.as_os_str());
    }
    let runs = argv("['p', '{name}']", &chosen);
    let got: Vec<_> = runs.iter().map(|run| run[1].clone()).collect();
    assert_eq!(got, names.map(OsString::from));
}

#[test]
fn every_placeholder_expands() {
    let chosen = selection(&["a.tar.gz"], &[]);
    let path = root().join("a.tar.gz");
    let mut joined = OsString::from("--in=");
    joined.push(&path);
    let got = argv(
        "['p', '--in={path}', '{dir}', '{name}', '{stem}', '{}', '{ x }']",
        &chosen,
    );
    let expected = os(&[
        "p".as_ref(),
        &joined,
        root().as_os_str(),
        "a.tar.gz".as_ref(),
        "a.tar".as_ref(),
        "{}".as_ref(),
        "{ x }".as_ref(),
    ]);
    assert_eq!(got, [expected]);
    let folder = argv("['p', '{stem}']", &selection(&[], &["v1.2"]));
    assert_eq!(folder[0][1], "v1.2");
}

#[test]
fn runs_once_per_path_only_for_single_path_placeholders() {
    let two = selection(&["a", "b"], &[]);
    assert_eq!(argv("['p', '{path}']", &two).len(), 2);
    assert_eq!(argv("['p', '{dir}']", &two).len(), 1);
    assert_eq!(argv("['p']", &two).len(), 1);
    let background = argv("['p', '{path}', '{dir}']", &selection(&[], &[]));
    let dir = root().into_os_string();
    assert_eq!(background, [vec!["p".into(), dir.clone(), dir]]);
}

#[cfg(unix)]
#[test]
fn non_utf8_names_survive_expansion() {
    use std::os::unix::ffi::OsStringExt;
    let name = OsString::from_vec(b"-\xff\xfe.txt".to_vec());
    let chosen = Selection {
        folder: root(),
        items: vec![Item {
            path: root().join(&name),
            is_dir: false,
        }],
    };
    let got = argv("['p', '{name}', '{path}']", &chosen);
    assert_eq!(got[0][1], name);
    assert_eq!(got[0][2], root().join(&name).into_os_string());
}

#[test]
fn shell_entries_get_values_through_the_environment() {
    let entry = entry("command = ['echo', '${path}']\nshell = true");
    let runs = expand(&entry, &selection(&["a.b", "c d"], &[]));
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].argv, ["echo ${path}"]);
    let value = |key| &runs[0].env.iter().find(|(k, _)| *k == key).unwrap().1;
    let paths = [root().join("a.b"), root().join("c d")];
    assert_eq!(value("FX_PATH"), paths[0].as_os_str());
    let mut joined = paths[0].clone().into_os_string();
    joined.push("\n");
    joined.push(&paths[1]);
    assert_eq!(value("FX_PATHS"), &joined);
    assert_eq!(value("FX_DIR"), root().as_os_str());
    assert_eq!(value("FX_NAME"), "a.b");
    assert_eq!(value("FX_STEM"), "a");
}

#[test]
fn invalid_entries_say_why() {
    let cases = [
        ("command = ['x']", Problem::NoLabel),
        ("label = 'l'", Problem::NoCommand),
        ("label = 'l'\ncommand = []", Problem::NoCommand),
        ("label = 'l'\ncommand = [' ']", Problem::NoCommand),
        (
            "label = 'l'\ncommand = ['x']\nmatch = { kind = [] }",
            Problem::NoKind,
        ),
        (
            "label = 'l'\ncommand = ['{path}']",
            Problem::ProgramPlaceholder,
        ),
        ("label = 'l'\ncommand = ['./x']", Problem::RelativeProgram),
        ("label = 'l'\ncommand = ['bin/x']", Problem::RelativeProgram),
        (
            "label = 'l'\ncommand = ['x', '{nope}']",
            Problem::UnknownPlaceholder("nope".to_owned()),
        ),
        (
            "label = 'l'\ncommand = ['x', '-{paths}']",
            Problem::PathsNotWhole,
        ),
        (
            "label = 'l'\ncommand = ['x', '{paths}', '{name}']",
            Problem::MixedPaths,
        ),
        (
            "label = 'l'\ncommand = ['x {path}']\nshell = true",
            Problem::ProgramPlaceholder,
        ),
    ];
    for (body, expected) in &cases[..cases.len() - 1] {
        assert_eq!(&problem(body), expected, "{body}");
        assert!(!expected.message().is_empty());
    }
    let script = "label = 'l'\ncommand = ['x {path}']\nshell = true";
    assert_eq!(problem(script), Problem::ShellPlaceholder);
}

#[test]
fn unknown_keys_and_values_are_syntax_problems() {
    for extra in [
        "colour = 'red'",
        "match = { kind = ['link'] }",
        "match = { count = 'two' }",
        "match = { os = ['bsd'] }",
        "match = { size = 1 }",
    ] {
        let found = problem(&format!("label = 'l'\ncommand = ['x']\n{extra}"));
        assert!(matches!(found, Problem::Syntax(_)), "{extra}: {found:?}");
    }
}

#[test]
fn absolute_programs_of_either_system_are_valid() {
    for program in ["x", "/usr/bin/x", r"C:\Tools\x.exe", r"\\host\share\x"] {
        entry(&format!("command = ['{program}']"));
    }
}

const MIXED: &str = r#"
[[context_menu]]
label = "good"
command = ["x", "{path}"]
match = { kind = ["file"], ext = ["rs"] }
labels = { de = "gut", "pt-BR" = "bom" }

[[context_menu]]
label = "broken"
command = ["./x"]
since = 1979-05-27T07:32:00Z
[context_menu.extra]
nested = [1, 2.5, { a = true }]

[[context_menu]]
label = "last"
command = ["y"]
"#;

#[test]
fn broken_entries_survive_a_save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, MIXED).unwrap();
    let settings = Settings::load_from(&path);
    assert_eq!(settings.context_menu.len(), 3);
    assert_eq!(settings.context_menu[1].label(), "broken");
    assert!(settings.context_menu[1].problem().is_some());
    settings.save_to(&path).unwrap();
    assert_eq!(Settings::load_from(&path), settings);
}

#[test]
fn a_value_that_is_no_list_is_kept_and_does_not_fail_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    for text in ["context_menu = 'oops'\n", "context_menu = [1, 'two']\n"] {
        fs::write(&path, text).unwrap();
        let settings = Settings::load_from(&path);
        assert!(!settings.context_menu.is_empty(), "{text}");
        assert!(settings.context_menu.iter().all(|e| e.entry().is_none()));
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), settings, "{text}");
    }
}

#[test]
fn the_form_round_trips_an_entry() {
    let full = entry(
        "icon = 'code'\ngroup = 'g'\ncommand = ['x', '-a b', '{path}']\nwait = true\n\
         match = { kind = ['file', 'dir', 'background'], ext = ['rs', 'md'], glob = 'a*', count = 'one', os = ['linux', 'windows', 'macos'] }\n\
         labels = { de = 'D', zh-CN = 'Z', pt-BR = 'P' }",
    );
    assert_eq!(EntryForm::from(&full).to_entry().unwrap(), full);
    let shell = entry("command = ['ls']\nshell = true");
    assert_eq!(EntryForm::from(&shell).to_entry().unwrap(), shell);
}

#[test]
fn editing_another_field_never_changes_the_command() {
    let body = "command = ['sh', '-c', \"a\\nb\", '', 'x', '']";
    let multiline = entry(body);
    let mut form = EntryForm::from(&multiline);
    form.label = "renamed".to_owned();
    assert_eq!(form.to_entry().unwrap().command, multiline.command);
    let script = entry("command = [\"echo a\\necho b\"]\nshell = true");
    assert_eq!(EntryForm::from(&script).to_entry().unwrap(), script);
}

#[test]
fn the_editor_never_overwrites_an_entry_that_changed_meanwhile() {
    let mut entries = parse(MIXED);
    let mut editor = MenuEditor::default();
    editor.select(&entries, 0);
    entries.remove(0);
    let before = entries.clone();
    editor.form.label = "stale".to_owned();
    editor.commit(&mut entries);
    assert_eq!(entries, before);

    editor.select(&entries, 1);
    entries.swap(0, 1);
    editor.form.label = "moved".to_owned();
    editor.commit(&mut entries);
    assert_eq!(entries[0].label(), "moved");
    assert_eq!(entries[1], before[0]);
}

#[test]
fn network_folders_and_batch_files_are_recognised() {
    for unc in [r"\\server\share", r"\\?\UNC\server\share"] {
        assert!(super::is_unc(unc.as_ref()), "{unc}");
    }
    for local in [r"C:\x", r"\\?\C:\x", r"\\.\pipe", "/home/x"] {
        assert!(!super::is_unc(local.as_ref()), "{local}");
    }
    assert!(super::is_batch("code.CMD".as_ref()) && super::is_batch("a.bat".as_ref()));
    assert!(!super::is_batch("cmd.exe".as_ref()));
}

#[cfg(windows)]
#[test]
fn shell_commands_refuse_a_network_folder() {
    let body = "command = ['exit 0']\nshell = true";
    let found = reports(body, r"\\localhost\nope".as_ref());
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("Network"), "{found:?}");
}

#[test]
fn the_form_cleans_up_its_text_fields() {
    let mut form = EntryForm::from(&entry("command = ['x']"));
    form.ext = " .rs, ,md ".to_owned();
    form.glob = "  ".to_owned();
    let built = form.to_entry().unwrap();
    assert_eq!(built.matches.ext, ["rs", "md"]);
    assert_eq!(built.matches.glob, None);
    assert_eq!(EntryForm::default().to_entry(), Err(Problem::NoLabel));
}

#[test]
fn the_editor_stores_only_valid_entries() {
    let mut entries = parse(MIXED);
    let before = entries.clone();
    let mut editor = MenuEditor::default();
    assert!(!editor.has_form() && editor.problem().is_none());

    editor.add();
    editor.commit(&mut entries);
    assert!(editor.is_new() && editor.problem() == Some(Problem::NoLabel));
    assert_eq!(entries, before);
    editor.form.label = "new".to_owned();
    editor.form.command = vec!["n".to_owned()];
    editor.commit(&mut entries);
    assert_eq!((editor.selected(), entries.len()), (Some(3), 4));

    editor.form.command = vec!["n".to_owned(), "{nope}".to_owned()];
    editor.commit(&mut entries);
    assert!(editor.problem().is_some());
    assert_eq!(entries[3].entry().unwrap().command, ["n"]);

    editor.select(&entries, 1);
    assert!(!editor.has_form() && editor.problem().is_some());
    editor.commit(&mut entries);
    assert_eq!(entries[1], before[1]);
    editor.remove(&mut entries);
    assert_eq!((editor.selected(), entries.len()), (None, 3));
}

#[test]
fn the_editor_moves_and_follows_its_entry() {
    let mut settings = Settings {
        context_menu: parse(MIXED),
        ..Settings::default()
    };
    let mut editor = MenuEditor::default();
    editor.select(&settings.context_menu, 2);
    editor.move_selected(&mut settings, true);
    assert_eq!(editor.selected(), Some(1));
    editor.move_selected(&mut settings, false);
    editor.move_selected(&mut settings, false);
    assert_eq!(editor.selected(), Some(2));

    settings.context_menu.remove(0);
    editor.sync(&settings.context_menu);
    assert_eq!(editor.selected(), Some(1));
    settings.context_menu.clear();
    editor.sync(&settings.context_menu);
    assert!(editor.selected().is_none() && !editor.has_form());
}

fn reports(body: &str, folder: &std::path::Path) -> Vec<String> {
    let entry = entry(body);
    let chosen = Selection {
        folder: folder.to_path_buf(),
        items: Vec::new(),
    };
    let found = std::sync::Mutex::new(Vec::new());
    super::run("l", entry.wait, &expand(&entry, &chosen), folder, |m| {
        found.lock().unwrap().push(m);
    });
    found.into_inner().unwrap()
}

#[test]
fn failures_are_reported_once() {
    let dir = tempfile::tempdir().unwrap();
    let failing = "command = ['exit 3']\nshell = true";
    assert_eq!(reports(failing, dir.path()), Vec::<String>::new());
    let waited = reports(&format!("{failing}\nwait = true"), dir.path());
    assert_eq!(waited.len(), 1);
    assert!(waited[0].contains('3'), "{waited:?}");
    let missing = reports("command = ['fx-no-such-program']", dir.path());
    assert_eq!(missing.len(), 1);
    assert!(missing[0].contains('l'), "{missing:?}");
    let fine = "command = ['exit 0']\nshell = true\nwait = true";
    assert_eq!(reports(fine, dir.path()), Vec::<String>::new());
}

#[test]
fn the_browsed_folder_never_chooses_the_program() {
    let dir = tempfile::tempdir().unwrap();
    let name = if cfg!(windows) {
        "fx-planted.exe"
    } else {
        "fx-planted"
    };
    fs::copy(std::env::current_exe().unwrap(), dir.path().join(name)).unwrap();
    assert_eq!(reports("command = ['fx-planted']", dir.path()).len(), 1);
}

#[cfg(windows)]
#[test]
fn bare_names_resolve_through_pathext() {
    let dir = tempfile::tempdir().unwrap();
    let body = "command = ['cmd', '/c', 'exit 0']\nwait = true";
    assert_eq!(reports(body, dir.path()), Vec::<String>::new());
}
