//! The user's own entries at the end of a context menu.

use super::icons::{self, lucide};
use super::menu;
use crate::action::Action;
use eframe::egui::Ui;
use fx_app::{Explorer, MenuNode, Selection, t};

/// Draws the entries that apply to `selection`; nothing where there are none.
pub(super) fn show(
    ui: &mut Ui,
    explorer: &Explorer,
    selection: Option<Selection>,
    actions: &mut Vec<Action>,
) {
    let Some(selection) = selection else {
        return;
    };
    let nodes = explorer.custom_menu(&selection);
    if nodes.is_empty() {
        return;
    }
    ui.separator();
    menu::heading(ui, t("menu.custom_actions"));
    let mut picked = None;
    lines(ui, &nodes, &mut picked);
    if let Some(index) = picked {
        actions.push(Action::RunMenuEntry { index, selection });
    }
}

fn lines(ui: &mut Ui, nodes: &[MenuNode], picked: &mut Option<usize>) {
    for node in nodes {
        line(ui, node, picked);
    }
}

fn line(ui: &mut Ui, node: &MenuNode, picked: &mut Option<usize>) {
    match node {
        MenuNode::Entry { index, label, icon } => {
            if menu::item(ui, icons::menu_entry(icon), label, "", true) {
                *picked = Some(*index);
            }
        }
        MenuNode::Group { label, entries } => {
            menu::submenu(ui, lucide::GROUP, label, |ui| lines(ui, entries, picked));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use fx_app::Settings;

    const SETTINGS: &str = "
        [[context_menu]]
        label = 'Plain'
        command = ['x']

        [[context_menu]]
        label = 'Nested'
        group = 'Open in'
        command = ['x']

        [[context_menu]]
        label = 'Elsewhere'
        command = ['x']
        match = { kind = ['background'] }
    ";

    fn harness() -> Harness<'static, Vec<Action>> {
        let folder = std::env::temp_dir();
        let settings: Settings = toml::from_str(SETTINGS).unwrap();
        let explorer = Explorer::with_settings(folder.clone(), settings, || {});
        let mut harness = Harness::new_ui_state(
            move |ui, actions: &mut Vec<Action>| {
                let selection = explorer.menu_selection_folder(&folder);
                show(ui, &explorer, selection, actions);
            },
            Vec::new(),
        );
        harness.run();
        harness
    }

    fn picked(actions: &[Action]) -> Vec<usize> {
        let index = |action: &Action| match action {
            Action::RunMenuEntry { index, .. } => Some(*index),
            _ => None,
        };
        actions.iter().filter_map(index).collect()
    }

    #[test]
    fn matching_entries_are_listed_and_a_click_runs_them() {
        let mut harness = harness();
        assert!(harness.query_by_label_contains("Elsewhere").is_none());
        assert!(picked(harness.state()).is_empty());
        harness.get_by_label_contains("Plain").click();
        harness.run();
        assert_eq!(picked(harness.state()), [0]);
    }

    #[test]
    fn a_group_opens_as_a_submenu() {
        let mut harness = harness();
        assert!(harness.query_by_label_contains("Nested").is_none());
        harness.get_by_label_contains("Open in").click();
        harness.run();
        harness.get_by_label_contains("Nested").click();
        harness.run();
        assert_eq!(picked(harness.state()), [1]);
    }
}
