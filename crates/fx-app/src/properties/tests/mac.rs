//! macOS rows and edits over made-up entries. Everything that could write stays in a temporary folder.

use super::super::edit::Pending;
use super::super::subject::Subject;
use super::super::{Item, Press, Properties, TabKind, Tri, tabs};
use super::fixtures::*;
use crate::t;
use fx_core::EntryKind;
use fx_core::meta::{
    EntryMeta, FLAG_HIDDEN, FLAG_LOCKED, MacMeta, MacVolume, Quarantine, UnixMeta, Xattr,
};
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

fn mac_meta(flags: u32) -> EntryMeta {
    EntryMeta {
        mac: Some(MacMeta {
            flags,
            ..MacMeta::default()
        }),
        ..meta(EntryKind::File)
    }
}

fn downloaded() -> EntryMeta {
    let mut entry = mac_meta(0);
    entry.mac = Some(MacMeta {
        flags: 0,
        type_id: Some("public.zip-archive".into()),
        volume: Some(MacVolume {
            name: Some("Macintosh HD".into()),
            mount_point: "/".into(),
        }),
        where_from: vec!["https://example.org/a.zip".into()],
        tags: vec!["Work".into(), "Red".into()],
        quarantine: Some(Quarantine {
            agent: Some("Safari".into()),
            time: Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
        }),
    });
    entry.xattrs = vec![Xattr {
        name: "user.comment".into(),
        value: b"hi".to_vec(),
    }];
    entry
}

fn tab(entries: &[EntryMeta], kind: TabKind, pending: &Pending) -> Vec<Item> {
    let subjects: Vec<Subject> = entries.iter().map(|e| subject("/p/x", e.clone())).collect();
    let totals = vec![done(0, 0, 0); subjects.len()];
    let tabs = tabs::build(&tabs::Content {
        failures: &[],
        subjects: &subjects,
        totals: &totals,
        done: true,
        identity: &me(),
        pending,
        sharing: None,
    });
    tabs.into_iter()
        .find(|t| t.kind == kind)
        .expect("tab")
        .items
}

fn flags(items: &[Item]) -> Vec<(Tri, bool)> {
    let found = items.iter().find_map(|item| match item {
        Item::Attributes { checks, .. } => Some(checks),
        _ => None,
    });
    let checks = found.expect("flags").iter();
    checks.map(|(_, check, on)| (check.state, *on)).collect()
}

#[test]
fn details_decode_origin_tags_and_download_mark() {
    let items = tab(&[downloaded()], TabKind::Details, &Pending::default());
    let row = |key| value_of(&items, key);
    assert_eq!(row("props.volume").as_deref(), Some("Macintosh HD (/)"));
    assert_eq!(row("props.type_id").as_deref(), Some("public.zip-archive"));
    let origin = row("props.where_from");
    assert_eq!(origin.as_deref(), Some("https://example.org/a.zip"));
    assert_eq!(row("props.tags").as_deref(), Some("Work, Red"));
    assert!(row("props.quarantine").unwrap().contains("Safari"));
    assert_eq!(labelled(&items, "user.comment").as_deref(), Some("hi"));
    let headings = items
        .iter()
        .filter(|i| **i == Item::Heading(t("props.xattrs").into()));
    assert_eq!(headings.count(), 1);
    assert!(matches!(items.last(), Some(Item::Buttons(b)) if b[0].0 == Press::RemoveQuarantine));
}

#[test]
fn a_plain_entry_has_no_attribute_section_and_a_bare_mark_still_shows() {
    let items = tab(&[mac_meta(0)], TabKind::Details, &Pending::default());
    assert!(!has_heading(&items, "props.xattrs"));
    assert!(!items.iter().any(|i| matches!(i, Item::Buttons(_))));
    let mut marked = mac_meta(0);
    marked.mac.as_mut().unwrap().quarantine = Some(Quarantine::default());
    let items = tab(&[marked], TabKind::Details, &Pending::default());
    let text = value_of(&items, "props.quarantine");
    assert_eq!(text.as_deref(), Some(t("props.quarantine_unknown")));
}

#[test]
fn differing_flags_are_mixed_and_only_the_owner_may_change_them() {
    let entries = [mac_meta(FLAG_HIDDEN), mac_meta(0)];
    let items = tab(&entries, TabKind::General, &Pending::default());
    assert_eq!(flags(&items), [(Tri::Off, true), (Tri::Mixed, true)]);
    assert!(has_heading(&items, "props.flags"));
    let mut foreign = mac_meta(FLAG_LOCKED);
    foreign.unix = Some(UnixMeta { uid: 0, ..unix(0) });
    let items = tab(&[foreign], TabKind::General, &Pending::default());
    assert_eq!(flags(&items), [(Tri::On, false), (Tri::Off, false)]);
    assert!(notes(&items).contains(&(t("props.flags_not_owner").into(), false)));
}

/// A window over a real file in `dir` that is read as the made-up entry.
fn open(dir: &Path, entry: EntryMeta) -> Properties {
    let path = dir.join("e");
    std::fs::write(&path, b"x").unwrap();
    let mut properties = Properties::open(vec![path.clone()], Arc::new(|| {})).unwrap();
    settle(&mut properties);
    properties.subjects = Some(vec![subject(path.to_str().unwrap(), entry)]);
    properties.identity = me();
    properties.rebuild(properties.totals());
    properties
}

fn settle(properties: &mut Properties) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while properties.busy() {
        assert!(Instant::now() < deadline, "did not settle");
        properties.poll();
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_clicked_flag_is_pending_until_clicked_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(dir.path(), mac_meta(FLAG_HIDDEN));
    properties.toggle_attribute(0x40);
    assert!(!properties.can_apply(), "unknown bits are fixed");
    properties.toggle_attribute(FLAG_LOCKED);
    let (targets, change) = properties.flags_change().unwrap();
    assert_eq!(targets, [dir.path().join("e")]);
    assert_eq!((change.set, change.clear), (FLAG_LOCKED, 0));
    assert!(properties.can_apply());
    assert!(properties.copy_all().contains(t("props.flag.locked")));
    properties.toggle_attribute(FLAG_LOCKED);
    assert!(!properties.can_apply());
}

// Elsewhere there are no flags and no download marks to write, which makes the failure path.
#[cfg(not(target_os = "macos"))]
#[test]
fn failures_to_write_flags_and_marks_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(dir.path(), downloaded());
    properties.press(Press::RemoveQuarantine);
    let error = properties.error().unwrap();
    let start = crate::tr("props.remove_quarantine_failed", &[("error", "")]);
    assert!(error.starts_with(&start), "{error}");
    properties.toggle_attribute(FLAG_HIDDEN);
    properties.apply();
    settle(&mut properties);
    assert!(properties.error().unwrap().contains("e"));
}
