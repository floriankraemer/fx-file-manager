use super::Windows;
use super::window::{Choice, Window, button_order};
use eframe::egui::{self, Key, OutputCommand, Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use fx_app::{AccountRow, Check, Explorer, Item, Press, Right, RightBox, Sid, TabKind, Tri, t, tr};
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct Fixture {
    explorer: Explorer,
    window: Window,
    closed: bool,
}

fn fixture(names: &[&str]) -> (tempfile::TempDir, Fixture) {
    let dir = tempfile::tempdir().unwrap();
    let paths: Vec<PathBuf> = names.iter().map(|name| dir.path().join(name)).collect();
    for path in &paths {
        std::fs::write(path, b"12345").unwrap();
    }
    let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
    let properties = explorer.open_properties(paths).unwrap();
    let mut window = Window::new(1, properties);
    settle(&mut explorer, &mut window);
    let fixture = Fixture {
        explorer,
        window,
        closed: false,
    };
    (dir, fixture)
}

fn settle(explorer: &mut Explorer, window: &mut Window) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while window.properties.busy() {
        assert!(Instant::now() < deadline, "properties did not settle");
        explorer.settle_properties(&mut window.properties);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn harness(fixture: Fixture) -> Harness<'static, Fixture> {
    let mut harness = Harness::builder().with_size([480.0, 900.0]).build_ui_state(
        |ui, f: &mut Fixture| {
            f.explorer.settle_properties(&mut f.window.properties);
            f.closed |= f.window.frame(ui);
        },
        fixture,
    );
    harness.run();
    harness
}

fn copied(harness: &Harness<'static, Fixture>) -> Option<String> {
    harness
        .output()
        .platform_output
        .commands
        .iter()
        .find_map(|command| match command {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
}

fn button<'h>(harness: &'h Harness<'static, Fixture>, key: &'static str) -> egui_kittest::Node<'h> {
    harness.get_by_role_and_label(Role::Button, t(key))
}

fn disabled(harness: &Harness<'static, Fixture>, key: &'static str) -> bool {
    button(harness, key).accesskit_node().is_disabled()
}

#[test]
fn clicking_a_row_copies_only_its_value() {
    let (_dir, fixture) = fixture(&["a"]);
    let mut harness = harness(fixture);
    let label = format!("{}: 5 B (5 bytes)", t("prop.size"));
    harness.get_by_role_and_label(Role::Button, &label).click();
    harness.step();
    assert_eq!(copied(&harness).as_deref(), Some("5 B (5 bytes)"));
    harness.step();
    let message = tr("props.copied", &[("value", "5 B (5 bytes)")]);
    assert!(harness.query_by_label(&message).is_some());
    assert!(harness.query_by_label(t("props.dates")).is_some());
}

#[test]
fn enter_on_a_focused_row_copies_it_and_other_keys_do_not() {
    let (dir, fixture) = fixture(&["a"]);
    let mut harness = harness(fixture);
    let folder = dir.path().display().to_string();
    let label = format!("{}: {folder}", t("props.location"));
    harness.get_by_role_and_label(Role::Button, &label).focus();
    harness.step();
    let message = tr("props.copied", &[("value", &folder)]);
    harness.key_press(Key::A);
    harness.run();
    assert!(harness.query_by_label(&message).is_none());
    harness.key_down(Key::Enter);
    harness.step();
    assert_eq!(copied(&harness), Some(folder));
}

#[test]
fn copy_all_copies_every_tab() {
    let (_dir, fixture) = fixture(&["a"]);
    let expected = fixture.window.properties.copy_all();
    let mut harness = harness(fixture);
    button(&harness, "props.copy_all").click();
    harness.step();
    assert_eq!(copied(&harness), Some(expected));
}

#[cfg(unix)]
#[test]
fn tabs_switch_and_the_owner_can_edit_boxes() {
    let (_dir, fixture) = fixture(&["a"]);
    let mut harness = harness(fixture);
    assert!(harness.query_by_label(t("props.special_bits")).is_none());
    harness.get_by_label(TabKind::Permissions.label()).click();
    harness.run();
    assert_eq!(harness.state().window.tab, TabKind::Permissions);
    let owner_read = format!("{} {}", t("props.owner"), t("props.read"));
    let node = harness.get_by_role_and_label(Role::CheckBox, &owner_read);
    assert!(!node.accesskit_node().is_disabled());
    assert!(harness.query_by_label(t("props.sticky")).is_some());
    harness.get_by_label(TabKind::Details.label()).click();
    harness.run();
    assert_eq!(harness.state().window.tab, TabKind::Details);
}

#[cfg(unix)]
#[test]
fn differing_modes_show_as_a_mixed_box() {
    use eframe::egui::accesskit::Toggled;
    use std::os::unix::fs::PermissionsExt;
    let (dir, mut fixture) = fixture(&["a", "b"]);
    let mode = |name: &str, mode| {
        std::fs::set_permissions(dir.path().join(name), PermissionsExt::from_mode(mode)).unwrap();
    };
    mode("a", 0o600);
    mode("b", 0o640);
    let paths = fixture.window.properties.paths().to_vec();
    fixture.window = Window::new(2, fixture.explorer.open_properties(paths).unwrap());
    settle(&mut fixture.explorer, &mut fixture.window);
    fixture.window.tab = TabKind::Permissions;
    let harness = harness(fixture);
    let toggled = |class: &'static str, right: &'static str| {
        let label = format!("{} {}", t(class), t(right));
        let node = harness.get_by_role_and_label(Role::CheckBox, &label);
        node.accesskit_node().toggled()
    };
    assert_eq!(toggled("props.group", "props.read"), Some(Toggled::Mixed));
    assert_eq!(toggled("props.owner", "props.read"), Some(Toggled::True));
    assert_eq!(toggled("props.others", "props.read"), Some(Toggled::False));
}

#[test]
fn enter_in_the_name_field_renames() {
    let (dir, fixture) = fixture(&["a"]);
    let mut harness = harness(fixture);
    harness.get_by_role(Role::TextInput).focus();
    harness.step();
    *harness.state_mut().window.properties.name_draft() = "b".into();
    harness.step();
    harness.key_press(Key::Enter);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !dir.path().join("b").exists() {
        assert!(Instant::now() < deadline, "not renamed");
        harness.step();
    }
}

#[test]
fn a_tab_that_does_not_exist_falls_back_to_general() {
    let (_dir, mut fixture) = fixture(&["a", "b"]);
    fixture.window.tab = TabKind::Details;
    let harness = harness(fixture);
    assert_eq!(harness.state().window.tab, TabKind::General);
    assert!(harness.query_by_label(TabKind::Details.label()).is_none());
}

#[test]
fn apply_is_only_offered_for_a_valid_new_name() {
    let (dir, fixture) = fixture(&["a"]);
    let mut harness = harness(fixture);
    assert!(disabled(&harness, "button.apply"));
    *harness.state_mut().window.properties.name_draft() = "x/y".into();
    harness.run();
    assert!(disabled(&harness, "button.apply"));
    assert!(harness.query_by_label(t("error.name_separator")).is_some());
    *harness.state_mut().window.properties.name_draft() = "b".into();
    harness.run();
    assert!(!disabled(&harness, "button.apply"));
    button(&harness, "button.apply").click();
    harness.step();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !dir.path().join("b").exists() {
        assert!(Instant::now() < deadline, "not renamed");
        harness.step();
    }
    assert!(!harness.state().closed);
}

#[test]
fn a_failed_apply_is_shown_in_the_window() {
    let (dir, fixture) = fixture(&["a"]);
    std::fs::write(dir.path().join("taken"), b"").unwrap();
    let mut harness = harness(fixture);
    *harness.state_mut().window.properties.name_draft() = "taken".into();
    harness.run();
    button(&harness, "button.ok").click();
    let message = tr("notice.exists", &[("name", "taken")]);
    let deadline = Instant::now() + Duration::from_secs(10);
    while harness.query_by_label(&message).is_none() {
        assert!(Instant::now() < deadline, "no error shown");
        harness.step();
    }
    assert!(!harness.state().closed);
}

#[test]
fn ok_cancel_and_escape_close_the_window() {
    let closes = |act: &dyn Fn(&mut Harness<'static, Fixture>)| {
        let (_dir, fixture) = fixture(&["a"]);
        let mut harness = harness(fixture);
        assert!(!harness.state().closed);
        act(&mut harness);
        harness.run();
        harness.state().closed
    };
    assert!(closes(&|h| button(h, "button.ok").click()));
    assert!(closes(&|h| button(h, "button.cancel").click()));
    assert!(closes(&|h| h.key_press(Key::Escape)));
    assert!(!closes(&|h| h.key_press(Key::A)));
}

#[test]
fn cancel_drops_the_typed_name() {
    let (dir, fixture) = fixture(&["a"]);
    let mut harness = harness(fixture);
    *harness.state_mut().window.properties.name_draft() = "b".into();
    button(&harness, "button.cancel").click();
    harness.run();
    assert!(harness.state().closed);
    assert!(dir.path().join("a").exists() && !dir.path().join("b").exists());
}

#[test]
fn the_footer_order_follows_the_platform() {
    use Choice::{Apply, Cancel, Ok};
    assert_eq!(button_order(true), [Cancel, Apply, Ok]);
    assert_eq!(button_order(false), [Ok, Cancel, Apply]);
}

#[test]
fn leaving_the_name_field_without_enter_renames_nothing() {
    let (dir, fixture) = fixture(&["a"]);
    let mut harness = harness(fixture);
    harness.get_by_role(Role::TextInput).focus();
    harness.step();
    *harness.state_mut().window.properties.name_draft() = "b".into();
    harness.step();
    button(&harness, "props.copy_all").focus();
    harness.run();
    assert!(!harness.state().window.properties.busy());
    assert!(dir.path().join("a").exists());
}

#[test]
fn shown_windows_stay_until_they_are_dismissed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a");
    std::fs::write(&path, b"").unwrap();
    let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
    let mut windows = Windows::default();
    windows.open(&egui::Context::default(), &mut explorer, vec![path]);
    let mut harness = Harness::builder()
        .with_size([800.0, 900.0])
        .build_ui_state(|ui, windows: &mut Windows| windows.show(ui.ctx()), windows);
    harness.run_steps(3);
    assert_eq!(harness.state().open.len(), 1);
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(harness.state().open.is_empty());
}

#[test]
fn the_same_selection_gets_one_window() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    std::fs::write(&a, b"").unwrap();
    std::fs::write(&b, b"").unwrap();
    let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
    let ctx = egui::Context::default();
    let mut windows = Windows::default();
    windows.open(&ctx, &mut explorer, Vec::new());
    assert!(windows.open.is_empty());
    windows.open(&ctx, &mut explorer, vec![a.clone(), b.clone()]);
    windows.open(&ctx, &mut explorer, vec![b, a.clone()]);
    assert_eq!(windows.open.len(), 1);
    windows.open(&ctx, &mut explorer, vec![a]);
    assert_eq!(windows.open.len(), 2);
    assert_ne!(windows.open[0].viewport_id(), windows.open[1].viewport_id());
    let deadline = Instant::now() + Duration::from_secs(10);
    while windows.open.iter().any(|w| w.properties.busy()) {
        assert!(Instant::now() < deadline, "properties did not settle");
        windows.poll(&ctx, &mut explorer);
    }
}

#[cfg(unix)]
mod editing {
    use super::*;
    use eframe::egui::accesskit::Toggled;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    use std::path::Path;

    fn mode(path: &Path) -> u32 {
        std::fs::symlink_metadata(path).unwrap().mode() & 0o7777
    }

    fn set_mode(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    /// The Permissions tab of `path`, which exists already.
    fn permissions(path: &Path) -> Harness<'static, Fixture> {
        let mut explorer = Explorer::new(path.parent().unwrap().to_path_buf(), || {});
        let properties = explorer.open_properties(vec![path.to_path_buf()]);
        let mut window = Window::new(1, properties.unwrap());
        settle(&mut explorer, &mut window);
        window.tab = TabKind::Permissions;
        harness(Fixture {
            explorer,
            window,
            closed: false,
        })
    }

    fn file() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        std::fs::write(&path, b"").unwrap();
        set_mode(&path, 0o644);
        (dir, path)
    }

    fn folder() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d");
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("a"), b"").unwrap();
        set_mode(&path.join("a"), 0o644);
        set_mode(&path, 0o755);
        (dir, path)
    }

    fn cell<'h>(
        harness: &'h Harness<'static, Fixture>,
        class: &'static str,
        right: &'static str,
    ) -> egui_kittest::Node<'h> {
        // Leaked: the node borrows its label for as long as the harness.
        let label = format!("{} {}", t(class), t(right)).leak();
        harness.get_by_role_and_label(Role::CheckBox, label)
    }

    fn wait(harness: &mut Harness<'static, Fixture>, done: impl Fn(&Fixture) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(harness.state()) {
            assert!(Instant::now() < deadline, "the apply did not finish");
            harness.step();
        }
    }

    fn idle(fixture: &Fixture) -> bool {
        !fixture.window.properties.busy()
    }

    #[test]
    fn clicked_boxes_are_written_on_apply() {
        let (_dir, path) = file();
        let mut harness = permissions(&path);
        assert!(disabled(&harness, "button.apply"));
        cell(&harness, "props.owner", "props.execute").click();
        harness.run();
        harness
            .get_by_role_and_label(Role::CheckBox, t("props.setuid"))
            .click();
        harness.run();
        let box_state = cell(&harness, "props.owner", "props.execute");
        assert_eq!(box_state.accesskit_node().toggled(), Some(Toggled::True));
        assert_eq!(mode(&path), 0o644);
        button(&harness, "button.apply").click();
        harness.step();
        wait(&mut harness, idle);
        assert_eq!(mode(&path), 0o4744);
    }

    #[test]
    fn a_typed_number_moves_the_boxes_and_a_wrong_one_is_explained() {
        let (_dir, path) = file();
        let mut harness = permissions(&path);
        let field = harness.get_by_role(Role::TextInput);
        field.focus();
        harness.step();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
        harness.get_by_role(Role::TextInput).type_text("9");
        harness.run();
        assert!(harness.query_by_label(t("props.octal_invalid")).is_some());
        assert!(disabled(&harness, "button.apply"));
        harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
        harness.get_by_role(Role::TextInput).type_text("600");
        harness.run();
        assert!(harness.query_by_label(t("props.octal_invalid")).is_none());
        let read = cell(&harness, "props.others", "props.read");
        assert_eq!(read.accesskit_node().toggled(), Some(Toggled::False));
        assert!(!disabled(&harness, "button.apply"));
    }

    #[test]
    fn a_group_is_picked_from_the_list() {
        let (_dir, path) = file();
        let current = std::fs::metadata(&path).unwrap().gid();
        let groups = fx_core::meta::identity().groups;
        let Some((gid, name)) = groups.into_iter().find(|(gid, _)| *gid != current) else {
            return;
        };
        let mut harness = permissions(&path);
        harness
            .get_by_role_and_label(Role::ComboBox, t("props.group"))
            .click();
        harness.run();
        let text = name.map_or(gid.to_string(), |name| format!("{name} ({gid})"));
        let entry = harness.get_by_label(&text).accesskit_node();
        assert_ne!(entry.toggled(), Some(Toggled::True), "not the current one");
        harness.get_by_label(&text).click();
        harness.run();
        harness
            .get_by_role_and_label(Role::ComboBox, t("props.group"))
            .click();
        harness.run();
        let entry = harness.get_by_role_and_label(Role::Button, &text);
        assert_eq!(entry.accesskit_node().toggled(), Some(Toggled::True));
        harness.key_press(Key::Escape);
        harness.run();
        assert!(!harness.state().closed, "Escape only closed the list");
        button(&harness, "button.apply").click();
        harness.step();
        wait(&mut harness, idle);
        assert_eq!(std::fs::metadata(&path).unwrap().gid(), gid);
    }

    #[test]
    fn the_owner_cannot_be_picked_and_files_have_no_recursion() {
        let (_dir, path) = file();
        let harness = permissions(&path);
        let owner = harness.get_by_role_and_label(Role::ComboBox, t("props.owner"));
        assert!(owner.accesskit_node().is_disabled());
        assert!(harness.query_by_label(t("props.owner_hint")).is_some());
        assert!(harness.query_by_label(t("props.recursive")).is_none());
    }

    #[test]
    fn a_link_shows_why_its_boxes_are_disabled() {
        let (dir, path) = file();
        let link = dir.path().join("l");
        symlink(&path, &link).unwrap();
        let harness = permissions(&link);
        assert!(
            harness
                .query_by_label(t("props.link_permissions"))
                .is_some()
        );
        let read = cell(&harness, "props.owner", "props.read");
        assert!(read.accesskit_node().is_disabled());
        let field = harness.get_by_role(Role::TextInput);
        assert!(field.accesskit_node().is_disabled());
    }

    /// A recursive group-write change waiting for its confirmation.
    fn asking(path: &Path, answer_with: &'static str) -> Harness<'static, Fixture> {
        let mut harness = permissions(path);
        harness.get_by_label(t("props.recursive")).click();
        harness.run();
        cell(&harness, "props.group", "props.write").click();
        harness.run();
        button(&harness, answer_with).click();
        harness.run();
        harness
    }

    fn question() -> String {
        tr("props.confirm_recursive", &[("name", "d")])
    }

    /// The button of the question, not the footer's of the same name.
    fn answer(harness: &Harness<'static, Fixture>, key: &'static str) {
        let buttons = harness.get_all_by_role_and_label(Role::Button, t(key));
        let mut enabled = buttons.filter(|b| !b.accesskit_node().is_disabled());
        // The question is drawn after the footer.
        enabled.next_back().expect("no button").click();
    }

    #[test]
    fn a_recursive_apply_is_confirmed_first() {
        let (_dir, path) = folder();
        let mut harness = asking(&path, "button.apply");
        assert!(harness.query_by_label(&question()).is_some());
        assert_eq!(mode(&path.join("a")), 0o644);
        answer(&harness, "button.apply");
        harness.step();
        wait(&mut harness, idle);
        assert_eq!((mode(&path), mode(&path.join("a"))), (0o775, 0o664));
        assert!(!harness.state().closed);
    }

    fn declined(decline: impl FnOnce(&mut Harness<'static, Fixture>)) {
        let (_dir, path) = folder();
        let mut harness = asking(&path, "button.ok");
        decline(&mut harness);
        harness.run();
        assert!(harness.query_by_label(&question()).is_none());
        assert!(!harness.state().closed);
        assert!(idle(harness.state()));
        assert_eq!(mode(&path), 0o755);
    }

    #[test]
    fn cancel_and_escape_answer_the_question_without_writing() {
        declined(|h| answer(h, "button.cancel"));
        declined(|h| h.key_press(Key::Escape));
    }

    #[test]
    fn ok_closes_after_the_yes() {
        let (_dir, path) = folder();
        let mut harness = asking(&path, "button.ok");
        answer(&harness, "button.apply");
        harness.step();
        wait(&mut harness, |f| f.closed);
        assert_eq!(mode(&path.join("a")), 0o664);
    }
}

/// The Windows rows are plain data, so they are drawn here on every host.
fn windows_rows(enabled: bool) -> Harness<'static, (Fixture, Vec<Item>)> {
    let sid = Sid::from_bytes(&[1, 0, 0, 0, 0, 0, 0, 5]).unwrap();
    let check = Check {
        bit: 2,
        state: Tri::On,
    };
    let right = |state| RightBox { state, enabled };
    let items = vec![
        Item::Attributes {
            label: "Attributes".into(),
            checks: vec![("Hidden".into(), check, enabled)],
        },
        Item::Accounts {
            rows: vec![AccountRow {
                sid,
                name: "sam".into(),
                summary: "Modify".into(),
                selected: true,
            }],
        },
        Item::Rights {
            columns: vec!["Allow".into(), "Deny".into()],
            rows: vec![(
                "Write".into(),
                Right::Write,
                [right(Tri::On), right(Tri::Mixed)],
            )],
        },
        Item::AddAccount,
        Item::Buttons(vec![(Press::Unblock, "Unblock".into(), enabled)]),
    ];
    let (_dir, fixture) = fixture(&["a"]);
    let mut harness = Harness::builder().with_size([480.0, 600.0]).build_ui_state(
        |ui, (f, items): &mut (Fixture, Vec<Item>)| {
            super::rows::show(ui, items, &mut f.window.properties);
        },
        (fixture, items),
    );
    harness.run();
    harness
}

#[test]
fn windows_rows_are_labelled_and_follow_their_enabled_state() {
    for enabled in [true, false] {
        let mut harness = windows_rows(enabled);
        for name in ["Hidden", "Write Allow", "Write Deny"] {
            let node = harness.get_by_role_and_label(Role::CheckBox, name);
            assert_eq!(node.accesskit_node().is_disabled(), !enabled, "{name}");
            node.click();
        }
        let unblock = harness.get_by_role_and_label(Role::Button, "Unblock");
        assert_eq!(unblock.accesskit_node().is_disabled(), !enabled);
        harness.get_by_label_contains("sam").click();
        harness
            .get_by_role_and_label(Role::Button, t("props.sec.add"))
            .click();
        harness.run();
        assert!(harness.query_by_label(t("props.sec.add_label")).is_some());
    }
}

#[test]
fn the_sharing_tab_of_a_folder_draws_its_setup_rows() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("site");
    std::fs::create_dir(&folder).unwrap();
    // No commands are given to the explorer, so the system is not asked.
    let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
    let properties = explorer.open_properties(vec![folder]).unwrap();
    let mut window = Window::new(1, properties);
    settle(&mut explorer, &mut window);
    window.tab = TabKind::Sharing;
    let expected = window.properties.copy_all();
    let harness = harness(Fixture {
        explorer,
        window,
        closed: false,
    });
    let tab = format!("[{}]", t("props.tab.sharing"));
    assert!(expected.contains(&tab));
    assert!(harness.query_by_label(t("props.tab.sharing")).is_some());
}
