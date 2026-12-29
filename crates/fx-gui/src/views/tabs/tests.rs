use super::show;
use egui::{PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use fx_app::{Explorer, GroupColor};
use std::path::PathBuf;

/// An explorer with one tab per name on real directories (last one active).
fn explorer(names: &[&str]) -> Explorer {
    let root = std::env::temp_dir().join(format!("fx-gui-tabs-{}", std::process::id()));
    let dir = |name: &str| -> PathBuf {
        let path = root.join(name);
        std::fs::create_dir_all(&path).unwrap();
        path
    };
    let mut explorer = Explorer::new(dir(names[0]), || {});
    for name in &names[1..] {
        explorer.new_tab(dir(name));
    }
    explorer
}

/// Renders the strip inside a top panel, as the app does.
fn harness_of(explorer: Explorer, width: f32) -> Harness<'static, Explorer> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(width, 500.0))
        // Tooltips fade in over several frames.
        .with_max_steps(20)
        .build_ui_state(
            |ui, explorer| {
                let frame = super::frame(ui.ctx());
                egui::Panel::top("tabs")
                    .frame(frame)
                    .show_separator_line(false)
                    .show(ui, |ui| show(ui, explorer, &mut Vec::new()));
            },
            explorer,
        );
    crate::theme::apply(&harness.ctx, &fx_app::Settings::default());
    harness.run();
    harness
}

fn harness() -> Harness<'static, Explorer> {
    harness_of(explorer(&["a", "b", "c"]), 800.0)
}

const MANY: [&str; 12] = [
    "alpha-folder",
    "bravo-folder",
    "charlie-folder",
    "delta-folder",
    "echo-folder",
    "foxtrot-folder",
    "golf-folder",
    "hotel-folder",
    "india-folder",
    "juliett-folder",
    "kilo-folder",
    "lima-folder",
];

/// Twelve tabs in a strip too narrow for them; the last one is active.
fn crowded() -> Harness<'static, Explorer> {
    harness_of(explorer(&MANY), 600.0)
}

/// Like a real user: move, wait, press, wait, release, each in its own frame.
fn click_at(harness: &mut Harness<'_, Explorer>, pos: Pos2, button: PointerButton) {
    harness.hover_at(pos);
    harness.run();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Default::default(),
        });
        harness.run();
    }
}

fn center(harness: &Harness<'_, Explorer>, label: &str) -> Pos2 {
    harness.get_by_label(label).rect().center()
}

fn titles(explorer: &Explorer) -> Vec<String> {
    explorer.tabs().iter().map(|t| t.title()).collect()
}

fn visible(harness: &Harness<'_, Explorer>, label: &str) -> bool {
    let x = center(harness, label).x;
    let left = harness.get_by_label("Scroll tabs left").rect().right();
    let right = harness.get_by_label("Scroll tabs right").rect().left();
    (left..right).contains(&x)
}

#[test]
fn dragging_a_tab_past_another_marks_the_gap_behind_it() {
    use crate::views::tab_drag;
    let mut harness = harness();
    let from = center(&harness, "a");
    let to = center(&harness, "+");
    harness.drag_at(from);
    harness.run();
    harness.hover_at(to);
    harness.run();
    let window = harness.state().window();
    let placed = tab_drag::placed(&harness.ctx, egui::ViewportId::ROOT, window);
    let end = tab_drag::Landing::Gap {
        gap: 3,
        group: None,
    };
    assert_eq!(
        tab_drag::target(&harness.ctx, &[placed]),
        Some((window, end))
    );
}

#[test]
fn close_button_closes_an_inactive_tab() {
    let mut harness = harness();
    let close = harness
        .get_all_by_label("Close tab")
        .next()
        .unwrap()
        .rect()
        .center();
    click_at(&mut harness, close, PointerButton::Primary);
    assert_eq!(titles(harness.state()), ["b", "c"]);
    assert_eq!(harness.state().active_index(), 1);
}

#[test]
fn close_button_closes_the_active_tab() {
    let mut harness = harness();
    let close = harness
        .get_all_by_label("Close tab")
        .last()
        .unwrap()
        .rect()
        .center();
    click_at(&mut harness, close, PointerButton::Primary);
    assert_eq!(titles(harness.state()), ["a", "b"]);
}

#[test]
fn clicking_a_title_selects_the_tab() {
    let mut harness = harness();
    let pos = center(&harness, "a");
    click_at(&mut harness, pos, PointerButton::Primary);
    assert_eq!(titles(harness.state()).len(), 3);
    assert_eq!(harness.state().active_index(), 0);
}

#[test]
fn clicking_tab_padding_selects_the_tab() {
    let mut harness = harness();
    let pos = harness.get_by_label("a").rect().left_center() + egui::vec2(4.0, 0.0);
    click_at(&mut harness, pos, PointerButton::Primary);
    assert_eq!(harness.state().active_index(), 0);
}

#[test]
fn middle_click_closes_the_tab() {
    let mut harness = harness();
    let pos = center(&harness, "a");
    click_at(&mut harness, pos, PointerButton::Middle);
    assert_eq!(titles(harness.state()), ["b", "c"]);
}

#[test]
fn a_strip_with_room_has_no_arrows() {
    let harness = harness();
    assert!(harness.query_by_label("Scroll tabs left").is_none());
}

#[test]
fn an_overflowing_strip_scrolls_to_the_active_tab() {
    let mut harness = crowded();
    assert!(visible(&harness, "lima-folder"));
    assert!(!visible(&harness, "alpha-folder"));
    harness.state_mut().set_active(0);
    harness.run();
    assert!(visible(&harness, "alpha-folder"));
    assert!(!visible(&harness, "lima-folder"));
}

#[test]
fn arrows_and_the_wheel_scroll_the_strip() {
    let mut harness = crowded();
    let x = |harness: &Harness<'_, Explorer>| center(harness, "lima-folder").x;
    let at_end = x(&harness);
    let left = center(&harness, "Scroll tabs left");
    click_at(&mut harness, left, PointerButton::Primary);
    assert_eq!(x(&harness), at_end + 120.0);
    let before = x(&harness);
    harness.hover_at(Pos2::new(300.0, left.y));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 50.0),
        phase: egui::TouchPhase::Move,
        modifiers: Default::default(),
        source: egui::MouseWheelSource::Wheel,
    });
    harness.run();
    assert!(x(&harness) > before);
}

#[test]
fn dragging_near_an_end_scrolls_the_strip() {
    let mut harness = crowded();
    let x = |harness: &Harness<'_, Explorer>| center(harness, "alpha-folder").x;
    let before = x(&harness);
    let from = center(&harness, "lima-folder");
    let left = center(&harness, "Scroll tabs left");
    harness.drag_at(from);
    harness.run();
    harness.hover_at(left);
    harness.step();
    // The app's part of a frame: it asks the strip under the pointer to scroll.
    for _ in 0..5 {
        let window = harness.state().window();
        let placed = crate::views::tab_drag::placed(&harness.ctx, egui::ViewportId::ROOT, window);
        crate::views::tab_drag::highlight(&harness.ctx, &[placed], window);
        harness.step();
    }
    assert!(x(&harness) > before);
}

/// Tabs `a` to `d` with `b` and `c` in the group "Work"; `d` is active.
fn grouped() -> (Harness<'static, Explorer>, u64) {
    let mut explorer = explorer(&["a", "b", "c", "d"]);
    let b = explorer.tabs()[1].id();
    let c = explorer.tabs()[2].id();
    let group = explorer.create_group(b).unwrap();
    explorer.add_to_group(c, group);
    explorer.rename_group(group, "Work".to_owned());
    (harness_of(explorer, 800.0), group)
}

#[test]
fn clicking_a_chip_collapses_and_expands_its_group() {
    let (mut harness, _) = grouped();
    let chip = center(&harness, "Work");
    click_at(&mut harness, chip, PointerButton::Primary);
    assert!(harness.query_by_label("b").is_none());
    assert!(harness.query_by_label("c").is_none());
    assert!(harness.query_by_label("d").is_some());
    click_at(&mut harness, chip, PointerButton::Primary);
    assert!(harness.query_by_label("b").is_some());
}

#[test]
fn a_collapsed_group_still_shows_the_active_tab() {
    let (mut harness, group) = grouped();
    harness.state_mut().set_active(1);
    harness.state_mut().toggle_group_collapsed(group);
    harness.run();
    assert!(harness.query_by_label("b").is_some());
    assert!(harness.query_by_label("c").is_none());
}

#[test]
fn an_unnamed_group_has_a_chip_too() {
    let mut explorer = explorer(&["a"]);
    let a = explorer.tabs()[0].id();
    explorer.create_group(a);
    let harness = harness_of(explorer, 800.0);
    let chip = harness.get_by_label("Unnamed group").rect();
    assert_eq!(chip.size(), egui::vec2(16.0, 16.0));
}

/// Drags from `from` to `to` and returns what a release there would do.
fn drag(
    harness: &mut Harness<'_, Explorer>,
    from: Pos2,
    to: Pos2,
) -> Option<crate::views::tab_drag::Landing> {
    use crate::views::tab_drag;
    harness.drag_at(from);
    harness.run();
    harness.hover_at(to);
    harness.run();
    let window = harness.state().window();
    let placed = tab_drag::placed(&harness.ctx, egui::ViewportId::ROOT, window);
    tab_drag::target(&harness.ctx, &[placed]).map(|(_, landing)| landing)
}

#[test]
fn dragging_between_members_joins_and_onto_a_tab_groups() {
    use crate::views::tab_drag::Landing;
    let (mut harness, group) = grouped();
    let from = center(&harness, "d");
    let c = harness.get_by_label("c").rect();
    let near_left = Pos2::new(c.left(), c.center().y);
    let landing = drag(&mut harness, from, near_left);
    let joined = Landing::Gap {
        gap: 2,
        group: Some(group),
    };
    assert_eq!(landing, Some(joined));
    let to = center(&harness, "a");
    harness.hover_at(to);
    harness.run();
    let window = harness.state().window();
    let placed = crate::views::tab_drag::placed(&harness.ctx, egui::ViewportId::ROOT, window);
    let a = harness.state().tabs()[0].id();
    assert_eq!(
        crate::views::tab_drag::target(&harness.ctx, &[placed]),
        Some((window, Landing::Onto(a)))
    );
}

#[test]
fn dragging_a_chip_moves_its_group() {
    use crate::views::tab_drag::Landing;
    let (mut harness, _) = grouped();
    let from = center(&harness, "Work");
    let to = center(&harness, "+");
    let end = Landing::Gap {
        gap: 4,
        group: None,
    };
    assert_eq!(drag(&mut harness, from, to), Some(end));
}

fn click(harness: &mut Harness<'_, Explorer>, label: &str) {
    let at = center(harness, label);
    click_at(harness, at, PointerButton::Primary);
}

/// Clicks a popup's entry that shares its name with something in the strip; popups open below it.
fn pick(harness: &mut Harness<'_, Explorer>, label: &str) {
    let entries = harness.get_all_by_label(label);
    let at = entries
        .map(|entry| entry.rect().center())
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .expect("no entry");
    click_at(harness, at, PointerButton::Primary);
}

fn right_click(harness: &mut Harness<'_, Explorer>, label: &str) {
    let at = center(harness, label);
    click_at(harness, at, PointerButton::Secondary);
}

fn group_of(explorer: &Explorer, index: usize) -> Option<u64> {
    explorer.tabs()[index].group()
}

#[test]
fn the_tab_menu_creates_a_group_and_cancel_takes_it_back() {
    let mut harness = harness();
    right_click(&mut harness, "b");
    assert!(
        harness
            .query_by_label_contains("Remove from group")
            .is_none()
    );
    assert!(
        harness
            .query_by_label_contains("Move tab to group")
            .is_none()
    );
    click(&mut harness, "Add tab to new group");
    assert!(group_of(harness.state(), 1).is_some());
    click(&mut harness, "Cancel");
    assert!(harness.state().groups().is_empty());
    assert!(harness.query_by_label("Done").is_none());
}

#[test]
fn the_new_group_editor_names_and_colors_live() {
    let mut harness = harness();
    right_click(&mut harness, "b");
    click(&mut harness, "Add tab to new group");
    harness.event(egui::Event::Text("Work".to_owned()));
    harness.run();
    click(&mut harness, "Red");
    let group = &harness.state().groups()[0];
    assert_eq!(
        (group.name.as_str(), group.color),
        ("Work", GroupColor::Red)
    );
    click(&mut harness, "Done");
    assert!(harness.query_by_label("Done").is_none());
    assert_eq!(harness.state().groups().len(), 1);
}

#[test]
fn the_tab_menu_moves_tabs_between_groups_and_closes_them() {
    let (mut harness, group) = grouped();
    right_click(&mut harness, "a");
    let entry = center(&harness, "Move tab to group");
    harness.hover_at(entry);
    harness.run();
    pick(&mut harness, "Work");
    assert_eq!(group_of(harness.state(), 2), Some(group));
    assert_eq!(titles(harness.state()), ["b", "c", "a", "d"]);
    right_click(&mut harness, "a");
    click(&mut harness, "Remove from group");
    assert_eq!(group_of(harness.state(), 2), None);
    right_click(&mut harness, "a");
    pick(&mut harness, "Close tab");
    assert_eq!(titles(harness.state()), ["b", "c", "d"]);
}

#[test]
fn right_clicking_a_chip_opens_the_group_editor() {
    let (mut harness, group) = grouped();
    right_click(&mut harness, "Work");
    // The harness has no native windows, so there is nowhere to move a group to.
    assert!(
        harness
            .query_by_label_contains("Move group to new window")
            .is_none()
    );
    click(&mut harness, "New tab in group");
    assert_eq!(group_of(harness.state(), 3), Some(group));
    right_click(&mut harness, "Work");
    click(&mut harness, "Save and close group");
    assert_eq!(titles(harness.state()), ["a", "d"]);
    assert_eq!(harness.state().saved_groups().len(), 1);
}

#[test]
fn the_group_editor_ungroups_deletes_and_closes_on_escape() {
    let (mut harness, _) = grouped();
    right_click(&mut harness, "Work");
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(harness.query_by_label_contains("Ungroup tabs").is_none());
    right_click(&mut harness, "Work");
    click(&mut harness, "Ungroup tabs");
    assert!(harness.state().groups().is_empty());
    assert_eq!(titles(harness.state()).len(), 4);
    let b = harness.state().tabs()[1].id();
    harness.state_mut().create_group(b);
    harness.run();
    right_click(&mut harness, "Unnamed group");
    click(&mut harness, "Delete group");
    assert_eq!(titles(harness.state()), ["a", "c", "d"]);
}

#[test]
fn the_list_all_button_needs_overflow_or_saved_groups() {
    let harness = harness();
    assert!(harness.query_by_label("List all tabs").is_none());
    assert!(crowded().query_by_label("List all tabs").is_some());
}

#[test]
fn the_list_activates_open_tabs() {
    let mut harness = crowded();
    click(&mut harness, "List all tabs");
    pick(&mut harness, "bravo-folder");
    assert_eq!(harness.state().active_index(), 1);
}

#[test]
fn the_list_reopens_and_deletes_saved_groups() {
    let (mut harness, group) = grouped();
    harness.state_mut().save_and_close_group(group);
    let a = harness.state().tabs()[0].id();
    let other = harness.state_mut().create_group(a).unwrap();
    harness.state_mut().rename_group(other, "Other".to_owned());
    harness.state_mut().save_and_close_group(other);
    harness.run();
    click(&mut harness, "List all tabs");
    assert!(harness.query_by_label_contains("2 tabs").is_some());
    assert!(harness.query_by_label_contains("1 tab").is_some());
    let delete = harness
        .get_all_by_label("Delete saved group")
        .last()
        .unwrap();
    let delete = delete.rect().center();
    click_at(&mut harness, delete, PointerButton::Primary);
    assert_eq!(harness.state().saved_groups().len(), 1);
    click(&mut harness, "Work 2 tabs");
    assert!(harness.state().saved_groups().is_empty());
    assert_eq!(titles(harness.state()), ["d", "b", "c"]);
    assert!(harness.query_by_label("List all tabs").is_none());
}

#[test]
fn only_cut_off_tabs_carry_their_full_path() {
    let has_path = |mut harness: Harness<'_, Explorer>, title: &str| {
        let path = harness.state().active().path().display().to_string();
        let tab = center(&harness, title);
        harness.hover_at(tab);
        harness.run();
        harness.query_all_by_label(&path).next().is_some()
    };
    let long = "a-folder-name-far-too-long-for-any-tab";
    assert!(has_path(harness_of(explorer(&[long]), 800.0), long));
    assert!(!has_path(harness(), "c"));
}

#[test]
fn cancel_puts_a_grouped_tab_back_into_its_group() {
    let (mut harness, group) = grouped();
    right_click(&mut harness, "b");
    click(&mut harness, "Add tab to new group");
    click(&mut harness, "Cancel");
    assert_eq!(titles(harness.state()), ["a", "b", "c", "d"]);
    assert_eq!(group_of(harness.state(), 1), Some(group));
    assert_eq!(harness.state().groups().len(), 1);
}

#[test]
fn right_clicking_another_chip_switches_the_editor() {
    let (mut harness, _) = grouped();
    let a = harness.state().tabs()[0].id();
    let other = harness.state_mut().create_group(a).unwrap();
    harness.state_mut().rename_group(other, "Other".to_owned());
    harness.run();
    right_click(&mut harness, "Other");
    right_click(&mut harness, "Work");
    click(&mut harness, "Ungroup tabs");
    let names: Vec<_> = harness.state().groups().iter().map(|g| &g.name).collect();
    assert_eq!(names, ["Other"]);
}

#[test]
fn collapsing_a_group_keeps_the_active_tab_in_view() {
    let mut harness = crowded();
    harness.state_mut().set_active(0);
    harness.run();
    harness.state_mut().set_active(6);
    harness.run();
    let tabs: Vec<u64> = harness.state().tabs().iter().map(|t| t.id()).collect();
    let group = harness.state_mut().create_group(tabs[0]).unwrap();
    for &tab in &tabs[1..6] {
        harness.state_mut().add_to_group(tab, group);
    }
    harness.run();
    assert!(visible(&harness, "golf-folder"));
    harness.state_mut().toggle_group_collapsed(group);
    harness.run();
    assert!(visible(&harness, "golf-folder"));
}
