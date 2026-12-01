use super::super::edit::Pending;
use super::super::model::{Item, Tri, as_text};
use super::super::permissions::{editable, items};
use super::super::subject::Subject;
use super::fixtures::*;
use crate::{t, tr};
use fx_core::EntryKind;
use fx_core::meta::Identity;
use std::path::PathBuf;

fn file(mode: u32) -> Subject {
    let mut meta = meta(EntryKind::File);
    meta.unix = Some(unix(mode));
    subject("/p/f", meta)
}

fn folder() -> Subject {
    subject("/p/d", meta(EntryKind::Dir))
}

fn link() -> Subject {
    let mut meta = meta(EntryKind::Symlink);
    meta.unix = Some(unix(0o120_777));
    subject("/p/l", meta)
}

fn stranger() -> Identity {
    Identity { uid: 5, ..me() }
}

/// Whether the grid, the octal field and the group list take input.
fn enabled(items: &[Item]) -> Vec<bool> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Matrix { enabled, .. }
            | Item::Octal { enabled, .. }
            | Item::Checks { enabled, .. }
            | Item::Toggle { enabled, .. } => Some(*enabled),
            Item::Choice {
                enabled, choices, ..
            } if !choices.is_empty() => Some(*enabled),
            _ => None,
        })
        .collect()
}

fn toggle_label(items: &[Item]) -> Option<(&str, bool)> {
    items.iter().find_map(|item| match item {
        Item::Toggle { label, checked, .. } => Some((label.as_str(), *checked)),
        _ => None,
    })
}

#[test]
fn the_owner_may_edit_and_sees_no_reason() {
    let items = selection_permissions(&[folder()]);
    assert!(notes(&items).is_empty());
    assert_eq!(enabled(&items), [true; 5]);
}

#[test]
fn the_owner_is_fixed_and_only_own_groups_are_offered() {
    let items = selection_permissions(&[file(0o644)]);
    let choices: Vec<_> = items
        .iter()
        .filter_map(|item| match item {
            Item::Choice {
                choices,
                enabled,
                hint,
                ..
            } => Some((choices.len(), *enabled, hint.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        choices,
        [
            (0, false, Some(t("props.owner_hint").to_owned())),
            (2, true, None)
        ]
    );
}

#[test]
fn someone_elses_entry_is_locked_with_the_owner_named() {
    let items = items(&[folder()], &stranger(), &Pending::default());
    assert_eq!(
        notes(&items),
        [(tr("props.not_owner", &[("owner", "alex")]), false)]
    );
    assert_eq!(enabled(&items), [false; 5]);
    assert_eq!(editable(&[folder()], &stranger()), None);
}

#[test]
fn a_nameless_owner_is_named_by_id() {
    let mut meta = meta(EntryKind::File);
    meta.unix.as_mut().unwrap().owner = None;
    let items = items(&[subject("/p/f", meta)], &stranger(), &Pending::default());
    assert_eq!(
        notes(&items),
        [(tr("props.not_owner", &[("owner", "1000")]), false)]
    );
}

#[test]
fn root_may_edit_anyones_entry() {
    let root = Identity { uid: 0, ..me() };
    assert!(editable(&[file(0o644)], &root).is_some());
}

#[test]
fn one_foreign_entry_locks_the_whole_selection() {
    let mut other = meta(EntryKind::File);
    other.unix.as_mut().unwrap().uid = 7;
    let subjects = [file(0o644), subject("/p/o", other)];
    let items = selection_permissions(&subjects);
    assert_eq!(
        notes(&items),
        [(t("props.not_owner_many").to_owned(), false)]
    );
    assert_eq!(editable(&subjects, &me()), None);
}

#[test]
fn a_link_alone_has_nothing_to_change() {
    let items = selection_permissions(&[link()]);
    assert_eq!(
        notes(&items),
        [(t("props.link_permissions").to_owned(), false)]
    );
    assert_eq!(matrix(&items).1, [[Tri::On; 3]; 3]);
    assert_eq!(editable(&[link()], &me()), None);
}

#[test]
fn links_in_a_selection_do_not_count_for_the_boxes() {
    let subjects = [file(0o600), link()];
    let editable = editable(&subjects, &me()).unwrap();
    assert_eq!(editable.modes, [0o600]);
    assert_eq!(editable.targets.len(), 2);
    assert!(!editable.folders);
    let items = selection_permissions(&subjects);
    assert_eq!(value_of(&items, "props.octal").as_deref(), Some("0600"));
    assert_eq!(
        value_of(&items, "props.symbolic").as_deref(),
        Some("rw-------")
    );
}

#[test]
fn unreadable_entries_are_not_targets() {
    let subjects = [file(0o600), unreadable("/p/gone")];
    let editable = editable(&subjects, &me()).unwrap();
    assert_eq!(editable.targets, [PathBuf::from("/p/f")]);
}

#[test]
fn nothing_is_editable_without_stored_permissions() {
    let mut fat = meta(EntryKind::File);
    fat.volume.stores_permissions = false;
    let mut none = meta(EntryKind::File);
    none.unix = None;
    assert_eq!(editable(&[subject("/p/a", fat)], &me()), None);
    assert_eq!(editable(&[subject("/p/a", none)], &me()), None);
    assert_eq!(editable(&[], &me()), None);
}

#[test]
fn only_a_selection_explains_mixed_boxes() {
    let several = selection_permissions(&[file(0o600), file(0o640)]);
    assert_eq!(notes(&several), [(t("props.mixed_hint").to_owned(), false)]);
    assert!(notes(&selection_permissions(&[file(0o600)])).is_empty());
}

#[test]
fn recursion_is_offered_only_for_folders() {
    assert_eq!(toggle_label(&selection_permissions(&[file(0o644)])), None);
    let one = selection_permissions(&[folder()]);
    assert_eq!(toggle_label(&one), Some((t("props.recursive"), false)));
    let mut pending = Pending::default();
    pending.recursive = true;
    let several = items(&[folder(), file(0o644)], &me(), &pending);
    assert_eq!(
        toggle_label(&several),
        Some((t("props.recursive_many"), true))
    );
}

#[test]
fn pending_changes_show_in_every_row_and_in_the_text() {
    let subjects = [file(0o100_644)];
    let mut pending = Pending::default();
    pending.toggle(&[0o644], 0o100);
    pending.choose_group(&[33], 1000);
    let items = items(&subjects, &me(), &pending);
    assert_eq!(value_of(&items, "props.octal").as_deref(), Some("0744"));
    assert_eq!(
        value_of(&items, "props.symbolic").as_deref(),
        Some("-rwxr--r--")
    );
    assert_eq!(
        value_of(&items, "props.group").as_deref(),
        Some("alex (1000)")
    );
}

#[test]
fn copied_text_has_the_number_when_all_agree() {
    let text = as_text("t", &built_tabs(&[file(0o640)], &[], true));
    let line = text
        .lines()
        .find(|line| line.starts_with(t("props.octal")))
        .unwrap();
    assert!(line.ends_with("0640"), "{line}");
}

#[test]
fn copied_text_says_mixed_for_a_mixed_number() {
    let tabs = built_tabs(&[file(0o600), file(0o640)], &[], true);
    let text = as_text("t", &tabs);
    let line = text
        .lines()
        .find(|line| line.starts_with(t("props.octal")))
        .unwrap();
    assert!(line.ends_with(t("props.mixed")), "{line}");
    assert!(text.contains("alex (1000)"));
}
