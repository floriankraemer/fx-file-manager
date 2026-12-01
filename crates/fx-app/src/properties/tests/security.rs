//! Windows rows and edits over made-up entries. Everything that could write stays in a temporary folder.

use super::super::subject::Subject;
use super::super::{Item, Press, Properties, RightBox, TabKind, Tri};
use super::fixtures::*;
use crate::{t, tr};
use fx_core::EntryKind;
use fx_core::meta::{
    ATTRIBUTE_ARCHIVE, ATTRIBUTE_HIDDEN, ATTRIBUTE_READONLY, ATTRIBUTE_SYSTEM, Account, Dacl,
    DaclEdit, EntryMeta, Right, Security, Sid, Stream, VersionInfo, WinMeta, WinVolume,
    ZONE_STREAM, plan,
};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn sid(n: u8) -> Sid {
    Sid::from_bytes(&[1, 1, 0, 0, 0, 0, 0, 5, n, 0, 0, 0]).unwrap()
}

fn account(n: u8, name: &str) -> Account {
    Account {
        sid: sid(n),
        name: name.into(),
    }
}

/// A list on which account 1 may read and execute.
fn dacl() -> Dacl {
    plan(&Dacl::default(), &[DaclEdit::Add(sid(1))], false)
}

/// The same list with the entry marked as inherited.
fn inherited() -> Dacl {
    let mut bytes = dacl().to_bytes().unwrap();
    bytes[9] |= 0x10;
    Dacl::parse(&bytes).unwrap()
}

fn security(dacl: Dacl) -> Security {
    Security {
        owner: Some(account(9, "PC\\alex")),
        accounts: vec![account(1, "PC\\sam")],
        sources: vec![Some("C:\\Users".into()); dacl.aces.len()],
        dacl: Some(dacl),
        writable: true,
    }
}

fn windows() -> WinMeta {
    WinMeta {
        attributes: ATTRIBUTE_ARCHIVE,
        security: Some(security(dacl())),
        ..WinMeta::default()
    }
}

fn win_meta(kind: EntryKind, windows: WinMeta) -> EntryMeta {
    EntryMeta {
        unix: None,
        windows: Some(windows),
        ..meta(kind)
    }
}

fn lookup(name: &str) -> io::Result<Account> {
    match name {
        "kim" => Ok(account(2, "PC\\kim")),
        _ => Err(io::ErrorKind::NotFound.into()),
    }
}

/// A window over real files in `dir` that are read as the made-up Windows entries.
fn open(dir: &Path, entries: &[(EntryKind, WinMeta)]) -> Properties {
    let subjects: Vec<Subject> = entries
        .iter()
        .enumerate()
        .map(|(index, (kind, windows))| {
            let path = dir.join(format!("e{index}"));
            match kind {
                EntryKind::Dir => std::fs::create_dir_all(&path).unwrap(),
                _ => std::fs::write(&path, b"x").unwrap(),
            }
            Subject {
                path,
                meta: Ok(win_meta(*kind, windows.clone())),
                type_text: "Text".into(),
                opens_with: None,
            }
        })
        .collect();
    let paths = subjects.iter().map(|s| s.path.clone()).collect();
    let mut properties = Properties::open(paths, Arc::new(|| {})).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while properties.busy() {
        assert!(Instant::now() < deadline, "did not settle");
        properties.poll();
    }
    properties.subjects = Some(subjects);
    properties.lookup = lookup;
    properties.rebuild(properties.totals());
    properties
}

/// Asks for the typed account and waits for the answer.
fn add_account(properties: &mut Properties) {
    properties.add_account();
    let deadline = Instant::now() + Duration::from_secs(10);
    while properties.looking_up() {
        assert!(Instant::now() < deadline, "no answer");
        properties.poll();
    }
}

fn one(dir: &Path, windows: WinMeta) -> Properties {
    open(dir, &[(EntryKind::File, windows)])
}

fn tab(properties: &Properties, kind: TabKind) -> &[Item] {
    let found = properties.tabs().iter().find(|tab| tab.kind == kind);
    &found.expect("tab").items
}

fn sec(properties: &Properties) -> &[Item] {
    tab(properties, TabKind::Permissions)
}

fn accounts(properties: &Properties) -> Vec<(String, String, bool)> {
    let rows = sec(properties).iter().find_map(|item| match item {
        Item::Accounts { rows } => Some(rows),
        _ => None,
    });
    let row = |r: &super::super::AccountRow| (r.name.clone(), r.summary.clone(), r.selected);
    rows.expect("accounts").iter().map(row).collect()
}

/// The allow and deny box of `right`.
fn boxes(properties: &Properties, right: Right) -> [RightBox; 2] {
    let found = sec(properties).iter().find_map(|item| match item {
        Item::Rights { rows, .. } => rows.iter().find(|(_, r, _)| *r == right),
        _ => None,
    });
    found.expect("rights").2
}

fn attributes(properties: &Properties) -> Vec<(Tri, bool)> {
    let found = tab(properties, TabKind::General)
        .iter()
        .find_map(|item| match item {
            Item::Attributes { checks, .. } => Some(checks),
            _ => None,
        });
    let checks = found.expect("attributes").iter();
    checks.map(|(_, check, on)| (check.state, *on)).collect()
}

fn button(properties: &Properties, press: Press) -> Option<bool> {
    sec(properties).iter().find_map(|item| match item {
        Item::Buttons(list) => list.iter().find(|(p, ..)| *p == press).map(|b| b.2),
        _ => None,
    })
}

fn toggle_enabled(properties: &Properties) -> Option<bool> {
    sec(properties).iter().find_map(|item| match item {
        Item::Toggle { enabled, .. } => Some(*enabled),
        _ => None,
    })
}

#[test]
fn attributes_show_with_system_fixed_and_can_be_changed_and_restored() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = one(dir.path(), windows());
    use Tri::{Off, On};
    assert_eq!(
        attributes(&properties),
        [
            (Off, true),
            (Off, true),
            (Off, false),
            (On, true),
            (Off, true)
        ]
    );
    properties.toggle_attribute(ATTRIBUTE_SYSTEM);
    properties.toggle_attribute(0x8000);
    assert!(!properties.can_apply(), "system and unknown bits are fixed");
    properties.toggle_attribute(ATTRIBUTE_HIDDEN);
    assert_eq!(attributes(&properties)[1].0, On);
    let (_, change) = properties.windows_change().unwrap();
    assert_eq!(change.attributes.set, ATTRIBUTE_HIDDEN);
    assert!(change.acl.is_empty() && !change.replace_children);
    assert!(properties.copy_all().contains(t("props.attr.hidden")));
    properties.toggle_attribute(ATTRIBUTE_HIDDEN);
    assert!(!properties.can_apply());
}

#[test]
fn differing_attributes_are_mixed_and_only_touched_boxes_are_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut readonly = windows();
    readonly.attributes = ATTRIBUTE_READONLY;
    let mut properties = open(
        dir.path(),
        &[(EntryKind::File, windows()), (EntryKind::File, readonly)],
    );
    assert_eq!(attributes(&properties)[0].0, Tri::Mixed);
    assert_eq!(attributes(&properties)[3].0, Tri::Mixed);
    let clicks = [Tri::On, Tri::Off, Tri::Mixed];
    for wanted in clicks {
        properties.toggle_attribute(ATTRIBUTE_READONLY);
        assert_eq!(attributes(&properties)[0].0, wanted);
    }
    assert!(properties.windows_change().is_none());
}

#[test]
fn the_security_tab_lists_owner_accounts_and_rights() {
    let dir = tempfile::tempdir().unwrap();
    let properties = one(dir.path(), windows());
    let items = sec(&properties);
    assert_eq!(value_of(items, "props.owner").as_deref(), Some("PC\\alex"));
    let read_execute = t("props.sec.right.read_execute").to_owned();
    assert_eq!(
        accounts(&properties),
        [("PC\\sam".into(), read_execute, true)]
    );
    let [allow, deny] = boxes(&properties, Right::Read);
    assert_eq!((allow.state, allow.enabled), (Tri::On, true));
    assert_eq!(deny.state, Tri::Off);
    assert_eq!(button(&properties, Press::Remove), Some(true));
    assert_eq!(button(&properties, Press::Advanced), Some(true));
    assert!(items.contains(&Item::AddAccount));
    assert_eq!(toggle_enabled(&properties), None, "no folder");
    assert!(value_of(items, "props.sec.inherited_from").is_none());
    assert!(properties.copy_all().contains("PC\\sam"));
    assert!(!properties.can_apply());
}

#[test]
fn clicking_a_right_changes_it_and_clicking_back_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = one(dir.path(), windows());
    properties.toggle_right(Right::Write, true);
    assert_eq!(boxes(&properties, Right::Write)[0].state, Tri::On);
    assert!(properties.can_apply());
    properties.toggle_right(Right::Write, true);
    assert!(!properties.can_apply() && properties.windows_change().is_none());
    properties.toggle_right(Right::Write, false);
    assert_eq!(boxes(&properties, Right::Write)[1].state, Tri::On);
    assert_eq!(accounts(&properties)[0].1, t("props.sec.special"));
    assert_eq!(properties.windows_change().unwrap().1.acl.len(), 1);
}

#[test]
fn inherited_rights_are_fixed_and_name_their_source() {
    let dir = tempfile::tempdir().unwrap();
    let mut entry = windows();
    entry.security = Some(security(inherited()));
    let mut properties = one(dir.path(), entry);
    let [allow, deny] = boxes(&properties, Right::Read);
    assert_eq!((allow.state, allow.enabled), (Tri::On, false));
    assert!(deny.enabled);
    assert!(boxes(&properties, Right::Write)[0].enabled);
    assert_eq!(
        value_of(sec(&properties), "props.sec.inherited_from").as_deref(),
        Some("C:\\Users")
    );
    assert_eq!(button(&properties, Press::Remove), Some(false));
    properties.press(Press::Remove);
    assert!(!properties.can_apply());
}

#[test]
fn accounts_are_added_by_name_selected_and_removed() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = one(dir.path(), windows());
    add_account(&mut properties);
    assert!(properties.account_error().is_none(), "nothing typed");
    *properties.account_draft() = "nobody".into();
    add_account(&mut properties);
    assert!(properties.account_error().unwrap().contains("nobody"));
    assert_eq!(accounts(&properties).len(), 1);
    *properties.account_draft() = "  kim ".into();
    add_account(&mut properties);
    assert!(properties.account_error().is_none() && properties.account_draft().is_empty());
    assert_eq!(accounts(&properties)[1].0, "PC\\kim");
    assert!(accounts(&properties)[1].2, "the new account is shown");
    assert!(properties.can_apply());
    properties.select_account(&sid(1));
    assert!(accounts(&properties)[0].2);
    properties.select_account(&sid(2));
    properties.press(Press::Remove);
    assert_eq!(accounts(&properties).len(), 1);
    assert!(
        !properties.can_apply(),
        "adding and removing changes nothing"
    );
    properties.press(Press::Remove);
    assert!(properties.can_apply());
}

#[test]
fn without_the_right_to_change_everything_is_fixed() {
    let dir = tempfile::tempdir().unwrap();
    let mut entry = windows();
    entry.security.as_mut().unwrap().writable = false;
    let mut properties = open(dir.path(), &[(EntryKind::Dir, entry)]);
    assert_eq!(notes(sec(&properties))[0].0, t("props.sec.read_only"));
    assert!(!boxes(&properties, Right::Write)[0].enabled);
    assert_eq!(toggle_enabled(&properties), Some(false));
    assert!(!sec(&properties).contains(&Item::AddAccount));
    assert_eq!(button(&properties, Press::Remove), Some(false));
    assert_eq!(button(&properties, Press::Advanced), Some(true));
    properties.toggle_right(Right::Write, true);
    properties.press(Press::Remove);
    properties.set_recursive(true);
    *properties.account_draft() = "kim".into();
    add_account(&mut properties);
    assert!(!properties.can_apply());
}

#[test]
fn unreadable_missing_and_link_lists_say_why() {
    let dir = tempfile::tempdir().unwrap();
    let mut hidden = windows();
    hidden.security = None;
    let mut open_to_all = windows();
    open_to_all.security.as_mut().unwrap().dacl = None;
    let cases = [
        (EntryKind::File, hidden, "props.sec.unreadable"),
        (EntryKind::File, open_to_all, "props.sec.no_list"),
        (EntryKind::Symlink, windows(), "props.link_permissions"),
    ];
    for (kind, entry, key) in cases {
        let properties = open(dir.path(), &[(kind, entry)]);
        assert_eq!(notes(sec(&properties))[0].0, t(key));
        assert!(properties.security().is_none(), "{key}");
    }
}

#[test]
fn replacing_inside_folders_is_confirmed_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(dir.path(), &[(EntryKind::Dir, windows())]);
    properties.set_recursive(true);
    let (targets, change) = properties.windows_change().unwrap();
    assert_eq!(targets, [dir.path().join("e0")]);
    assert!(change.replace_children && change.acl.is_empty());
    properties.apply();
    let question = tr("props.confirm_replace", &[("name", "e0")]);
    assert_eq!(properties.confirmation(), Some(question));
    properties.toggle_right(Right::Write, true);
    properties.cancel_recursive();
    assert!(properties.windows_change().unwrap().1.acl.is_empty());
}

#[test]
fn replacing_warns_when_a_folder_hands_nothing_down() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(dir.path(), &[(EntryKind::Dir, windows())]);
    let warning = (t("props.sec.nothing_inherited").to_owned(), true);
    properties.set_recursive(true);
    // The made-up list of the folder applies to the folder only.
    assert!(notes(sec(&properties)).contains(&warning));
    properties.set_recursive(false);
    assert!(!notes(sec(&properties)).contains(&warning));
}

#[test]
fn a_selection_combines_accounts_and_marks_differences() {
    let dir = tempfile::tempdir().unwrap();
    let mut empty = windows();
    empty.security = Some(security(Dacl::default()));
    let mut properties = open(
        dir.path(),
        &[(EntryKind::File, windows()), (EntryKind::File, empty)],
    );
    assert_eq!(accounts(&properties)[0].1, t("props.mixed"));
    assert_eq!(boxes(&properties, Right::Read)[0].state, Tri::Mixed);
    assert_eq!(button(&properties, Press::Advanced), None);
    properties.toggle_right(Right::Read, true);
    assert_eq!(boxes(&properties, Right::Read)[0].state, Tri::On);
    assert!(properties.can_apply());
}

#[cfg(not(windows))]
#[test]
fn failures_to_apply_or_to_open_the_dialog_are_shown() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = one(dir.path(), windows());
    properties.press(Press::Advanced);
    assert!(properties.error().is_some());
    properties.toggle_attribute(ATTRIBUTE_HIDDEN);
    properties.apply();
    let deadline = Instant::now() + Duration::from_secs(10);
    while properties.applying() {
        assert!(Instant::now() < deadline, "did not finish");
        properties.poll();
    }
    assert!(properties.error().is_some(), "nothing writes these here");
}

#[test]
fn details_show_identity_version_and_streams() {
    let dir = tempfile::tempdir().unwrap();
    let entry = WinMeta {
        file_id: Some(0xA1B2C),
        links: Some(1),
        volume: Some(WinVolume {
            label: "OS".into(),
            root: "C:\\".into(),
            serial: 0x8C1F_22A0,
        }),
        short_name: Some("WEBSIT~1".into()),
        version: Some(VersionInfo {
            product: Some("Tool".into()),
            version: Some("4.2.1.0".into()),
            company: None,
        }),
        streams: vec![
            Stream {
                name: ZONE_STREAM.into(),
                size: 26,
                zone: Some(3),
            },
            Stream {
                name: "notes".into(),
                size: 5,
                zone: None,
            },
        ],
        ..windows()
    };
    let properties = one(dir.path(), entry);
    let items = tab(&properties, TabKind::Details);
    let row = |key| value_of(items, key);
    assert_eq!(row("props.file_id").as_deref(), Some("0x00000000000A1B2C"));
    let volume = tr(
        "props.volume_serial",
        &[("volume", "OS (C:)"), ("serial", "8C1F-22A0")],
    );
    assert_eq!(row("props.volume"), Some(volume));
    assert_eq!(row("props.short_name").as_deref(), Some("WEBSIT~1"));
    assert_eq!(row("props.version").as_deref(), Some("4.2.1.0"));
    assert_eq!(row("props.company"), None);
    let zone = format!("{} (ZoneId=3)", t("props.zone.internet"));
    assert_eq!(labelled(items, ZONE_STREAM), Some(zone));
    assert_eq!(labelled(items, "notes").as_deref(), Some("5 B"));
    assert!(matches!(items.last(), Some(Item::Buttons(_))));
}

#[test]
fn details_without_a_download_mark_offer_no_unblock() {
    let dir = tempfile::tempdir().unwrap();
    let properties = one(dir.path(), windows());
    let items = tab(&properties, TabKind::Details);
    assert!(!items.iter().any(|item| matches!(item, Item::Buttons(_))));
    assert!(!has_heading(items, "props.version_info"));
    assert!(!has_heading(items, "props.streams"));
}

#[test]
fn unblock_removes_the_mark_and_reports_a_missing_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = one(dir.path(), windows());
    let mut mark = dir.path().join("e0").into_os_string();
    mark.push(":Zone.Identifier");
    std::fs::write(&mark, "[ZoneTransfer]").unwrap();
    properties.press(Press::Unblock);
    assert!(properties.error().is_none());
    assert!(std::fs::read(&mark).is_err());
    properties.press(Press::Unblock);
    assert!(properties.error().is_some());
}

#[test]
fn only_the_answer_to_the_latest_lookup_counts() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = one(dir.path(), windows());
    *properties.account_draft() = "kim".into();
    properties.add_account();
    assert!(properties.looking_up());
    let stale = properties.lookups;
    *properties.account_draft() = "nobody".into();
    properties.add_account();
    assert!(!properties.looked_up(stale, "kim", lookup("kim")));
    assert!(properties.looking_up());
    assert_eq!(accounts(&properties).len(), 1);
    properties.cancel_lookup();
    let cancelled = properties.lookups - 1;
    assert!(!properties.looked_up(cancelled, "kim", lookup("kim")));
    assert!(!properties.can_apply() && properties.account_error().is_none());
}

#[test]
fn an_account_with_nothing_or_only_refusals_is_summed_up_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut inherit_only = dacl().to_bytes().unwrap();
    inherit_only[9] |= 0x08;
    let refusal = DaclEdit::Grant {
        sid: sid(1),
        allow: false,
        right: Right::Read,
        on: true,
    };
    let cases = [
        (Dacl::parse(&inherit_only).unwrap(), "props.sec.none"),
        (
            plan(&Dacl::default(), &[refusal], false),
            "props.sec.denied",
        ),
    ];
    for (list, key) in cases {
        let mut entry = windows();
        entry.security = Some(security(list));
        let properties = one(dir.path(), entry);
        assert_eq!(accounts(&properties)[0].1, t(key));
    }
}

#[test]
fn one_folder_that_hands_down_access_is_replaced_without_warning() {
    let dir = tempfile::tempdir().unwrap();
    let mut entry = windows();
    entry.security = Some(security(plan(
        &Dacl::default(),
        &[DaclEdit::Add(sid(1))],
        true,
    )));
    let mut properties = open(dir.path(), &[(EntryKind::Dir, entry)]);
    properties.set_recursive(true);
    let label = sec(&properties).iter().find_map(|item| match item {
        Item::Toggle { label, .. } => Some(label.as_str()),
        _ => None,
    });
    assert_eq!(label, Some(t("props.sec.replace")));
    let warning = (t("props.sec.nothing_inherited").to_owned(), true);
    assert!(!notes(sec(&properties)).contains(&warning));
}

#[test]
fn only_an_editable_selection_explains_mixed_boxes() {
    let dir = tempfile::tempdir().unwrap();
    let hint = (t("props.mixed_hint").to_owned(), false);
    let mut locked = windows();
    locked.security.as_mut().unwrap().writable = false;
    let file = |windows| (EntryKind::File, windows);
    let cases = [
        (vec![file(windows())], false),
        (vec![file(windows()), file(windows())], true),
        (vec![file(locked.clone()), file(locked)], false),
    ];
    for (entries, shown) in cases {
        let properties = open(dir.path(), &entries);
        assert_eq!(notes(sec(&properties)).contains(&hint), shown);
    }
}

#[test]
fn a_stream_that_is_no_download_mark_offers_no_unblock() {
    let dir = tempfile::tempdir().unwrap();
    let mut entry = windows();
    entry.streams = vec![Stream {
        name: "notes".into(),
        size: 5,
        zone: None,
    }];
    let properties = one(dir.path(), entry);
    let items = tab(&properties, TabKind::Details);
    assert!(has_heading(items, "props.streams"));
    assert!(!items.iter().any(|item| matches!(item, Item::Buttons(_))));
}

#[test]
fn no_account_is_looked_up_while_a_question_waits() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(dir.path(), &[(EntryKind::Dir, windows())]);
    properties.set_recursive(true);
    properties.apply();
    assert!(properties.confirmation().is_some());
    *properties.account_draft() = "kim".into();
    properties.add_account();
    assert!(!properties.looking_up());
}

#[test]
fn a_selection_keeps_its_download_marks() {
    let dir = tempfile::tempdir().unwrap();
    let mut properties = open(
        dir.path(),
        &[(EntryKind::File, windows()), (EntryKind::File, windows())],
    );
    properties.press(Press::Unblock);
    assert_eq!(properties.error(), None);
}
