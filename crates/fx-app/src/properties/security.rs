//! The Security tab of Windows entries. Empty where there are no access lists.

use super::edit::Pending;
use super::model::{AccountRow, Item, Press, RightBox, Tri, heading, mono, note, value};
use super::permissions::shared;
use super::subject::Subject;
use super::winpending::{List, right_state};
use fx_core::EntryKind;
use fx_core::meta::{Account, Dacl, Right, Security, Sid, plan};

const RIGHTS: [(Right, &str); 5] = [
    (Right::Full, "props.sec.right.full"),
    (Right::Modify, "props.sec.right.modify"),
    (Right::ReadExecute, "props.sec.right.read_execute"),
    (Right::Read, "props.sec.right.read"),
    (Right::Write, "props.sec.right.write"),
];

struct Entry<'a> {
    kind: EntryKind,
    security: Option<&'a Security>,
}

impl Entry<'_> {
    fn list(&self) -> Option<List<'_>> {
        let dacl = self.security?.dacl.as_ref()?;
        Some((dacl, self.kind == EntryKind::Dir))
    }
}

/// The readable entries; empty unless all are Windows entries.
fn entries(subjects: &[Subject]) -> Vec<Entry<'_>> {
    let metas = subjects.iter().filter_map(|s| s.meta.as_ref().ok());
    let entries: Option<Vec<Entry>> = metas
        .map(|meta| {
            meta.windows.as_ref().map(|windows| Entry {
                kind: meta.kind,
                security: windows.security.as_ref(),
            })
        })
        .collect();
    entries.unwrap_or_default()
}

fn lists<'a>(entries: &'a [Entry]) -> Option<Vec<List<'a>>> {
    entries.iter().map(Entry::list).collect()
}

/// Why nothing can be changed.
fn locked(entries: &[Entry]) -> Option<&'static str> {
    if entries.iter().any(|e| e.kind == EntryKind::Symlink) {
        return Some("props.link_permissions");
    }
    if entries.iter().any(|e| e.security.is_none()) {
        return Some("props.sec.unreadable");
    }
    if entries.iter().any(|e| e.list().is_none()) {
        return Some("props.sec.no_list");
    }
    let writable = entries
        .iter()
        .all(|e| e.security.is_some_and(|s| s.writable));
    (!writable).then_some("props.sec.read_only")
}

/// What of a selection the user may change.
pub(super) struct Editable {
    lists: Vec<(Dacl, bool)>,
    /// A folder is selected, so the content can be replaced.
    pub folders: bool,
}

impl Editable {
    pub fn lists(&self) -> Vec<List<'_>> {
        self.lists.iter().map(|(d, folder)| (d, *folder)).collect()
    }
}

/// `None` when the tab is read-only.
pub(super) fn editable(subjects: &[Subject]) -> Option<Editable> {
    let entries = entries(subjects);
    if entries.is_empty() || locked(&entries).is_some() {
        return None;
    }
    let lists = lists(&entries)?;
    Some(Editable {
        folders: lists.iter().any(|(_, folder)| *folder),
        lists: lists.into_iter().map(|(d, f)| (d.clone(), f)).collect(),
    })
}

/// Every account of the lists as they would be, then the added ones that lost all entries.
fn accounts(lists: &[List], pending: &Pending) -> Vec<Sid> {
    let planned = lists
        .iter()
        .flat_map(|&(dacl, folder)| plan(dacl, &pending.windows.acl, folder).accounts());
    let added = pending.windows.added.iter().map(|a| a.sid.clone());
    let mut found = Vec::new();
    for sid in planned.chain(added) {
        if !found.contains(&sid) {
            found.push(sid);
        }
    }
    found
}

/// The account whose boxes are shown: the chosen one, else the first.
pub(super) fn selected(subjects: &[Subject], pending: &Pending) -> Option<Sid> {
    let entries = entries(subjects);
    let accounts = accounts(&lists(&entries)?, pending);
    let chosen = pending.windows.selected.as_ref();
    chosen
        .filter(|sid| accounts.contains(sid))
        .or(accounts.first())
        .cloned()
}

fn name(entries: &[Entry], pending: &Pending, sid: &Sid) -> String {
    let read = entries
        .iter()
        .filter_map(|e| e.security)
        .flat_map(|s| &s.accounts);
    let mut known = read.chain(&pending.windows.added);
    known
        .find(|account| &account.sid == sid)
        .map_or_else(|| sid.to_string(), |account| account.name.clone())
}

/// The widest right an account has, in one word.
fn summary(dacl: &Dacl, sid: &Sid) -> String {
    let allowed = dacl.granted(sid, true).all();
    let denied = dacl.granted(sid, false).all();
    let key = match (allowed, denied) {
        (0, 0) => "props.sec.none",
        (0, _) => "props.sec.denied",
        (_, 0) => RIGHTS
            .iter()
            .find(|(right, _)| right.is_in(allowed, true))
            .map_or("props.sec.special", |(_, key)| key),
        _ => "props.sec.special",
    };
    crate::t(key).to_owned()
}

fn account_list(
    entries: &[Entry],
    lists: &[List],
    pending: &Pending,
    chosen: Option<&Sid>,
) -> Item {
    let rows = accounts(lists, pending).into_iter().map(|sid| {
        let each = lists
            .iter()
            .map(|&(dacl, folder)| summary(&plan(dacl, &pending.windows.acl, folder), &sid));
        AccountRow {
            name: name(entries, pending, &sid),
            summary: shared(each),
            selected: chosen == Some(&sid),
            sid,
        }
    });
    Item::Accounts {
        rows: rows.collect(),
    }
}

/// Inherited rights cannot be taken away here, so their boxes are fixed.
fn right_box(
    lists: &[List],
    pending: &Pending,
    sid: &Sid,
    allow: bool,
    right: Right,
    enabled: bool,
) -> RightBox {
    let inherited = lists
        .iter()
        .all(|(dacl, _)| right.is_in(dacl.granted(sid, allow).inherited, allow));
    let state = right_state(lists, &pending.windows.acl, sid, allow, right);
    RightBox {
        state,
        enabled: enabled && !(inherited && state == Tri::On),
    }
}

fn rights(lists: &[List], pending: &Pending, sid: &Sid, enabled: bool) -> Item {
    let columns = ["props.sec.allow", "props.sec.deny"].map(|key| crate::t(key).to_owned());
    let rows = RIGHTS.map(|(right, key)| {
        let boxes =
            [true, false].map(|allow| right_box(lists, pending, sid, allow, right, enabled));
        (crate::t(key).to_owned(), right, boxes)
    });
    Item::Rights {
        columns: columns.to_vec(),
        rows: rows.to_vec(),
    }
}

/// The folder an inherited entry of the account comes from.
fn source(security: &Security, sid: &Sid) -> Option<String> {
    let aces = security.dacl.as_ref()?.aces.iter().zip(&security.sources);
    let mut own = aces.filter(|(ace, _)| ace.is_inherited() && ace.sid().as_ref() == Some(sid));
    own.find_map(|(_, source)| source.clone())
}

fn owner(entries: &[Entry]) -> Vec<Item> {
    let names = entries.iter().map(|entry| {
        let owner = entry.security.and_then(|s| s.owner.as_ref());
        owner.map_or_else(|| "—".to_owned(), |account: &Account| account.name.clone())
    });
    vec![
        heading("props.ownership"),
        value("props.owner", shared(names)),
    ]
}

/// The boxes of the chosen account.
fn details(entries: &[Entry], lists: &[List], pending: &Pending, sid: &Sid) -> Vec<Item> {
    let enabled = locked(entries).is_none();
    let title = crate::tr(
        "props.sec.permissions_for",
        &[("name", &name(entries, pending, sid))],
    );
    let mut items = vec![Item::Heading(title), rights(lists, pending, sid, enabled)];
    if let [only] = entries {
        let from = only.security.and_then(|security| source(security, sid));
        items.extend(from.map(|from| mono("props.sec.inherited_from", from)));
    }
    items
}

/// Whether every folder would still allow something inside after the edits.
fn hands_down(lists: &[List], pending: &Pending) -> bool {
    lists
        .iter()
        .filter(|(_, folder)| *folder)
        .all(|&(dacl, folder)| plan(dacl, &pending.windows.acl, folder).hands_down_access())
}

fn actions(entries: &[Entry], lists: &[List], pending: &Pending, sid: Option<&Sid>) -> Vec<Item> {
    let enabled = locked(entries).is_none();
    let mut items = Vec::new();
    if entries.iter().any(|e| e.kind == EntryKind::Dir) {
        let key = match entries.len() {
            1 => "props.sec.replace",
            _ => "props.sec.replace_many",
        };
        items.push(Item::Toggle {
            label: crate::t(key).to_owned(),
            checked: pending.recursive,
            enabled,
        });
        items.extend((pending.recursive && !hands_down(lists, pending)).then(|| {
            let text = crate::t("props.sec.nothing_inherited").to_owned();
            note(text, true)
        }));
    }
    if enabled {
        items.push(Item::AddAccount);
    }
    let removable = sid.is_some_and(|sid| {
        let mut planned = lists
            .iter()
            .map(|&(dacl, folder)| plan(dacl, &pending.windows.acl, folder));
        planned.any(|dacl| dacl.has_own_entry(sid))
    });
    let mut buttons = vec![(
        Press::Remove,
        crate::t("props.sec.remove").to_owned(),
        enabled && removable,
    )];
    // The native dialog shows one entry.
    if entries.len() == 1 {
        let label = crate::t("props.sec.advanced").to_owned();
        buttons.push((Press::Advanced, label, true));
    }
    items.push(Item::Buttons(buttons));
    items
}

pub(super) fn items(subjects: &[Subject], pending: &Pending) -> Vec<Item> {
    let entries = entries(subjects);
    if entries.is_empty() {
        return Vec::new();
    }
    let mut items: Vec<Item> = locked(&entries)
        .map(|key| note(crate::t(key).to_owned(), false))
        .into_iter()
        .collect();
    if items.is_empty() && entries.len() > 1 {
        items.push(note(crate::t("props.mixed_hint").to_owned(), false));
    }
    items.extend(owner(&entries));
    let lists = lists(&entries).unwrap_or_default();
    let sid = selected(subjects, pending);
    if !lists.is_empty() {
        items.push(heading("props.sec.accounts"));
        items.push(account_list(&entries, &lists, pending, sid.as_ref()));
    }
    if let Some(sid) = &sid {
        items.extend(details(&entries, &lists, pending, sid));
    }
    items.extend(actions(&entries, &lists, pending, sid.as_ref()));
    items
}
