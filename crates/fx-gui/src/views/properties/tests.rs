use super::Windows;
use super::window::{Choice, Window, button_order};
use eframe::egui::{self, Key, OutputCommand, Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use fx_app::{Explorer, TabKind, t, tr};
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
fn tabs_switch_and_permissions_are_read_only() {
    let (_dir, fixture) = fixture(&["a"]);
    let mut harness = harness(fixture);
    assert!(harness.query_by_label(t("props.special_bits")).is_none());
    harness.get_by_label(TabKind::Permissions.label()).click();
    harness.run();
    assert_eq!(harness.state().window.tab, TabKind::Permissions);
    let owner_read = format!("{} {}", t("props.owner"), t("props.read"));
    let node = harness.get_by_role_and_label(Role::CheckBox, &owner_read);
    assert!(node.accesskit_node().is_disabled());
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
