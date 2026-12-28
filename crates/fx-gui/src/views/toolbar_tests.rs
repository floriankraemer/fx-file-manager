use super::*;
use eframe::egui::{Event, Key, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use fx_app::{LoadState, tr};
use std::fs;
use std::path::{MAIN_SEPARATOR, PathBuf};
use std::time::{Duration, Instant};

struct Bar {
    explorer: Explorer,
    path_edit: Option<PathEdit>,
    /// Clicks that reached the stand-in for the file view behind the dropdown.
    behind: usize,
    /// Keys the toolbar let through to whatever is drawn after it.
    leaked: Vec<Key>,
}

struct Fixture {
    dir: tempfile::TempDir,
    harness: Harness<'static, Bar>,
}

const KEYS: [Key; 5] = [
    Key::ArrowUp,
    Key::ArrowDown,
    Key::Tab,
    Key::Enter,
    Key::Escape,
];

fn frame(ui: &mut Ui, bar: &mut Bar) {
    bar.explorer.poll();
    show(ui, &mut bar.explorer, &mut bar.path_edit, &mut Vec::new());
    for key in KEYS {
        if ui.input(|i| i.key_pressed(key)) {
            bar.leaked.push(key);
        }
    }
    let size = ui.available_size();
    if ui.allocate_exact_size(size, Sense::click()).1.clicked() {
        bar.behind += 1;
    }
}

fn fixture(folders: &[&str]) -> Fixture {
    sized(folders, vec2(700.0, 500.0))
}

fn sized(folders: &[&str], size: egui::Vec2) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    for folder in folders {
        fs::create_dir_all(dir.path().join(folder)).unwrap();
    }
    let bar = Bar {
        explorer: Explorer::new(dir.path().to_path_buf(), || {}),
        path_edit: None,
        behind: 0,
        leaked: Vec::new(),
    };
    let mut harness = Harness::builder()
        .with_size(size)
        .build_ui_state(frame, bar);
    harness.step();
    Fixture { dir, harness }
}

impl Fixture {
    fn path(&self, name: &str) -> PathBuf {
        // Component by component, so Windows does not end up with mixed separators.
        name.split('/')
            .fold(self.dir.path().to_path_buf(), |path, part| path.join(part))
    }

    fn label(&self, name: &str) -> String {
        self.path(name).display().to_string()
    }

    fn current(&self) -> PathBuf {
        self.harness.state().explorer.active().path().to_path_buf()
    }

    fn text(&self) -> Option<&str> {
        let edit = self.harness.state().path_edit.as_ref();
        edit.map(|e| e.text.as_str())
    }

    fn steps(&mut self) {
        for _ in 0..4 {
            self.harness.step();
        }
    }

    fn visit(&mut self, name: &str) {
        let path = self.path(name);
        self.harness.state_mut().explorer.navigate(path);
        // Only a folder that was shown becomes recent.
        let deadline = Instant::now() + Duration::from_secs(10);
        while !matches!(
            self.harness.state().explorer.active().state(),
            LoadState::Loaded(_)
        ) {
            assert!(Instant::now() < deadline, "{name} did not load");
            self.harness.step();
            std::thread::sleep(Duration::from_millis(1));
        }
        self.steps();
    }

    fn open(&mut self) {
        self.harness.get_by_label(t("tip.edit_path")).click();
        self.steps();
    }

    fn type_text(&mut self, text: &str) {
        self.harness.event(Event::Text(text.into()));
        self.steps();
    }

    fn press(&mut self, key: Key) {
        self.harness.key_press(key);
        self.steps();
    }

    fn shows(&self, name: &str) -> bool {
        let label = self.label(name);
        self.harness.query_by_label(&label).is_some()
    }

    fn wait_for(&mut self, name: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !self.shows(name) {
            assert!(Instant::now() < deadline, "{name} was not suggested");
            self.harness.step();
            std::thread::sleep(Duration::from_millis(1));
        }
        self.steps();
    }

    fn top(&self, name: &str) -> f32 {
        self.harness.get_by_label(&self.label(name)).rect().top()
    }

    fn selected(&self, name: &str) -> bool {
        let label = self.label(name);
        let node = self.harness.get_by_label(&label);
        node.accesskit_node().is_selected() == Some(true)
    }

    fn pointer(&mut self, pos: Pos2, pressed: bool) {
        self.harness.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
        self.harness.step();
    }
}

#[test]
fn toolbar_renders_without_text_glyphs() {
    let f = fixture(&[]);
    f.harness.get_by_label(t("tip.back"));
    f.harness.get_by_label(t("tip.refresh"));
}

#[test]
fn clicking_the_path_bar_lists_recent_folders_newest_first() {
    let mut f = fixture(&["a", "b"]);
    f.visit("a");
    f.visit("b");
    f.visit("");
    f.open();
    f.harness.get_by_label(t("suggest.recent"));
    assert!(f.top("b") < f.top("a"));
}

#[test]
fn a_path_too_long_for_the_bar_can_still_be_edited() {
    let deep = ["a-rather-long-folder-name"; 6].join("/");
    let mut f = sized(&[&deep], vec2(420.0, 500.0));
    f.visit(&deep);
    f.open();
    assert_eq!(f.text(), Some(f.label(&deep).as_str()));
}

#[test]
fn without_history_the_subfolders_are_listed() {
    let mut f = fixture(&["alpha"]);
    f.open();
    f.wait_for("alpha");
    assert!(f.harness.query_by_label(t("suggest.recent")).is_none());
}

#[test]
fn a_bare_name_filters_the_current_folder() {
    let mut f = fixture(&["alpha", "beta"]);
    f.open();
    f.type_text("alp");
    f.wait_for("alpha");
    assert!(!f.shows("beta"));
    let caption = tr(
        "suggest.folders_in",
        &[("path", &f.dir.path().display().to_string())],
    );
    f.harness.get_by_label(&caption);
}

#[test]
fn arrows_wrap_and_enter_goes_to_the_highlighted_row() {
    let mut f = fixture(&["a1", "a2"]);
    f.open();
    f.type_text("a");
    f.wait_for("a2");
    assert!(!f.selected("a1") && !f.selected("a2"));
    f.press(Key::ArrowUp);
    assert!(f.selected("a2"));
    f.press(Key::ArrowDown);
    assert!(f.selected("a1"));
    f.press(Key::ArrowDown);
    f.press(Key::Enter);
    assert_eq!(f.current(), f.path("a2"));
    assert_eq!(f.text(), None);
    assert_eq!(f.harness.state().leaked, []);
}

#[test]
fn typing_resets_the_highlight() {
    let mut f = fixture(&["ab1", "ab2"]);
    f.open();
    f.type_text("a");
    f.wait_for("ab1");
    f.press(Key::ArrowDown);
    f.type_text("b");
    assert!(!f.selected("ab1"));
}

#[test]
fn enter_without_a_highlight_goes_to_the_typed_text() {
    let mut f = fixture(&["al", "alpha"]);
    f.open();
    f.type_text("alpha");
    f.wait_for("alpha");
    f.press(Key::Enter);
    assert_eq!(f.current(), f.path("alpha"));
    assert_eq!(f.harness.state().leaked, []);
}

#[test]
fn tab_completes_the_first_row_and_lists_its_subfolders() {
    let mut f = fixture(&["alpha/inner"]);
    f.open();
    f.type_text("al");
    f.wait_for("alpha");
    f.press(Key::Tab);
    let completed = format!("{}{MAIN_SEPARATOR}", f.label("alpha"));
    assert_eq!(f.text(), Some(completed.as_str()));
    f.wait_for("alpha/inner");
    // The cursor is at the end and the field still has the keyboard.
    f.type_text("in");
    assert_eq!(f.text(), Some(format!("{completed}in").as_str()));
    assert_eq!(f.harness.state().leaked, []);
}

#[test]
fn tab_completes_the_highlighted_row() {
    let mut f = fixture(&["a1", "a2"]);
    f.open();
    f.type_text("a");
    f.wait_for("a2");
    f.press(Key::ArrowUp);
    f.press(Key::Tab);
    assert!(f.text().unwrap().starts_with(&f.label("a2")));
}

#[test]
fn a_click_goes_to_the_row_without_reaching_the_view_behind() {
    let mut f = fixture(&["alpha"]);
    f.open();
    f.wait_for("alpha");
    let pos = f.harness.get_by_label(&f.label("alpha")).rect().center();
    f.harness.event(Event::PointerMoved(pos));
    f.harness.step();
    // One frame each: egui_kittest frames are long enough to turn a held press into no click.
    f.pointer(pos, true);
    assert!(f.text().is_some(), "the press must not end the edit");
    f.pointer(pos, false);
    f.steps();
    assert_eq!(f.current(), f.path("alpha"));
    assert_eq!(f.text(), None);
    assert_eq!(f.harness.state().behind, 0);
}

#[test]
fn a_click_on_the_caption_keeps_the_field_focused() {
    let mut f = fixture(&["a"]);
    f.visit("a");
    f.visit("");
    f.open();
    f.harness.get_by_label(t("suggest.recent")).click();
    f.steps();
    f.type_text("x");
    assert!(f.text().is_some_and(|text| text.ends_with('x')));
    assert_eq!(f.harness.state().behind, 0);
}

#[test]
fn escape_closes_the_list_then_the_field() {
    let mut f = fixture(&["alpha"]);
    f.open();
    f.wait_for("alpha");
    f.press(Key::Escape);
    assert!(!f.shows("alpha"));
    assert!(f.text().is_some());
    f.press(Key::Escape);
    assert_eq!(f.text(), None);
    assert_eq!(f.harness.state().leaked, []);
}

#[test]
fn typing_and_arrows_reopen_the_list() {
    let mut f = fixture(&["alpha"]);
    f.open();
    f.wait_for("alpha");
    f.press(Key::Escape);
    f.press(Key::ArrowDown);
    assert!(f.selected("alpha"));
    f.press(Key::Escape);
    f.type_text("al");
    f.wait_for("alpha");
}

#[test]
fn escape_with_nothing_to_list_closes_the_field() {
    let mut f = fixture(&[]);
    f.open();
    f.type_text("zzz");
    f.press(Key::Escape);
    assert_eq!(f.text(), None);
}

#[test]
fn losing_focus_closes_the_field() {
    let mut f = fixture(&["alpha"]);
    f.open();
    f.wait_for("alpha");
    let pos = Pos2::new(350.0, 480.0);
    f.harness.event(Event::PointerMoved(pos));
    f.pointer(pos, true);
    f.pointer(pos, false);
    f.steps();
    assert_eq!(f.text(), None);
    assert!(!f.shows("alpha"));
}

#[test]
fn switching_tabs_closes_the_field() {
    let mut f = fixture(&["alpha"]);
    f.open();
    f.wait_for("alpha");
    let path = f.path("alpha");
    f.harness.state_mut().explorer.new_tab(path);
    f.steps();
    assert_eq!(f.text(), None);
    assert!(!f.shows("alpha"));
}

#[test]
fn ten_long_rows_fit_the_width_of_a_narrow_window() {
    let names: Vec<String> = (0..12)
        .map(|i| format!("{i:02}-{}", "long".repeat(30)))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut f = sized(&names, vec2(420.0, 500.0));
    f.open();
    f.wait_for(names[9]);
    assert!(!f.shows(names[10]));
    let row = f.harness.get_by_label(&f.label(names[9])).rect();
    assert!(row.left() >= 0.0 && row.right() <= 420.0, "{row:?}");
    assert!(row.bottom() <= 500.0, "{row:?}");
    assert_eq!(row.height(), egui_theme::widgets::MENU_ITEM_HEIGHT);
}

#[test]
fn a_short_window_scrolls_to_the_highlighted_row() {
    let names = ["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9"];
    let mut f = sized(&names, vec2(700.0, 200.0));
    f.open();
    f.wait_for("a0");
    f.press(Key::ArrowUp);
    for _ in 0..30 {
        f.harness.step();
    }
    assert!(f.top("a9") < 200.0);
}
