//! The Permissions tab of one or several entries. Empty where the platform has no Unix permissions.

use super::edit::Pending;
use super::model::{Check, Item, heading, mono, note, row, value};
use super::subject::Subject;
use fx_core::EntryKind;
use fx_core::meta::{EntryMeta, Identity, UnixMeta, symbolic};
use std::path::PathBuf;

/// Right shifts of the owner, group and others bit triplets.
const CLASSES: [(&str, u32); 3] = [("props.owner", 6), ("props.group", 3), ("props.others", 0)];
const RIGHTS: [u32; 3] = [4, 2, 1];
const SPECIAL: [(&str, u32); 3] = [
    ("props.setuid", 0o4000),
    ("props.setgid", 0o2000),
    ("props.sticky", 0o1000),
];

type Entry<'a> = (&'a EntryMeta, &'a UnixMeta);

/// What of a selection the user may change.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Editable {
    pub targets: Vec<PathBuf>,
    pub modes: Vec<u32>,
    pub gids: Vec<u32>,
    /// A folder is selected, so the change can reach inside.
    pub folders: bool,
}

/// `None` when the tab is read-only.
pub(super) fn editable(subjects: &[Subject], identity: &Identity) -> Option<Editable> {
    let entries = entries(subjects)?;
    if !stored(&entries) || locked(&entries, identity).is_some() {
        return None;
    }
    let readable = subjects.iter().filter(|s| s.meta.is_ok());
    Some(Editable {
        targets: readable.map(|s| s.path.clone()).collect(),
        modes: modes(&entries),
        gids: entries.iter().map(|(_, unix)| unix.gid).collect(),
        folders: entries.iter().any(|(meta, _)| meta.kind == EntryKind::Dir),
    })
}

/// The readable entries; `None` unless there are some and all have Unix permissions.
fn entries(subjects: &[Subject]) -> Option<Vec<Entry<'_>>> {
    let metas = subjects.iter().filter_map(|s| s.meta.as_ref().ok());
    let entries: Option<Vec<Entry>> = metas
        .map(|meta| meta.unix.as_ref().map(|unix| (meta, unix)))
        .collect();
    entries.filter(|entries| !entries.is_empty())
}

fn stored(entries: &[Entry]) -> bool {
    entries
        .iter()
        .all(|(meta, _)| meta.volume.stores_permissions)
}

fn is_link((meta, _): &Entry) -> bool {
    meta.kind == EntryKind::Symlink
}

/// Links have no permissions of their own, so they only count when nothing else is selected.
fn modes(entries: &[Entry]) -> Vec<u32> {
    let links_only = entries.iter().all(is_link);
    let counted = entries.iter().filter(|e| links_only || !is_link(e));
    counted.map(|(_, unix)| unix.mode).collect()
}

/// Why nothing can be changed.
fn locked(entries: &[Entry], identity: &Identity) -> Option<String> {
    if entries.iter().all(is_link) {
        return Some(crate::t("props.link_permissions").to_owned());
    }
    let (_, foreign) = entries
        .iter()
        .find(|(_, unix)| !identity.may_change(unix.uid))?;
    if entries.len() > 1 {
        return Some(crate::t("props.not_owner_many").to_owned());
    }
    let owner = foreign.owner.clone().unwrap_or(foreign.uid.to_string());
    Some(crate::tr("props.not_owner", &[("owner", &owner)]))
}

pub(super) fn items(subjects: &[Subject], identity: &Identity, pending: &Pending) -> Vec<Item> {
    let Some(entries) = entries(subjects) else {
        return Vec::new();
    };
    if !stored(&entries) {
        return unstored(&entries);
    }
    let reason = locked(&entries, identity);
    let enabled = reason.is_none();
    let several = entries.len() > 1;
    let modes = modes(&entries);
    let folders = entries.iter().all(|(meta, _)| meta.kind == EntryKind::Dir);
    let mut items: Vec<Item> = reason.into_iter().map(|text| note(text, false)).collect();
    if enabled && several {
        items.push(note(crate::t("props.mixed_hint").to_owned(), false));
    }
    items.extend([
        heading("props.ownership"),
        owner(&entries),
        group(&entries, identity, pending, enabled),
        heading("props.access"),
        matrix(&modes, folders, pending, enabled),
        Item::Octal {
            label: crate::t("props.octal").to_owned(),
            value: pending.octal_text(&modes),
            error: pending
                .octal_is_invalid()
                .then(|| crate::t("props.octal_invalid").to_owned()),
            enabled,
        },
        symbolic_row(&entries, pending),
        heading("props.special_bits"),
        special_bits(&modes, pending, enabled),
    ]);
    let single = (!several).then(|| entries[0].0);
    items.extend(single.map(acl).unwrap_or_default());
    items.extend(recursion(&entries, pending, enabled));
    items.extend(single.map(security_context).unwrap_or_default());
    items
}

/// Where owner and mode come from the mount options there is nothing to change.
fn unstored(entries: &[Entry]) -> Vec<Item> {
    let [(meta, unix)] = entries else {
        let text = crate::t("props.no_permissions_many").to_owned();
        return vec![note(text, false)];
    };
    let fs = meta.volume.fs.clone().unwrap_or_default();
    let mut items = vec![
        note(crate::tr("props.no_permissions", &[("fs", &fs)]), false),
        heading("props.access"),
        mono("props.effective", symbolic(meta.kind, unix.mode)),
    ];
    if let Some(mount) = &meta.volume.mount {
        items.push(mono("props.mount_options", mount.options.clone()));
    }
    items
}

/// `alex (1000)`, or the bare id when it has no name.
pub(super) fn account(name: Option<&str>, id: u32) -> String {
    match name {
        Some(name) => format!("{name} ({id})"),
        None => id.to_string(),
    }
}

/// The common value, or "(mixed)".
pub(super) fn shared(mut values: impl Iterator<Item = String>) -> String {
    let first = values.next().unwrap_or_default();
    match values.all(|v| v == first) {
        true => first,
        false => crate::t("props.mixed").to_owned(),
    }
}

/// Giving an entry away needs root, which fx never asks for.
fn owner(entries: &[Entry]) -> Item {
    let owners = entries
        .iter()
        .map(|(_, u)| account(u.owner.as_deref(), u.uid));
    Item::Choice {
        label: crate::t("props.owner").to_owned(),
        value: shared(owners),
        choices: Vec::new(),
        enabled: false,
        hint: Some(crate::t("props.owner_hint").to_owned()),
    }
}

/// Only the user's own groups can be chosen.
fn group(entries: &[Entry], identity: &Identity, pending: &Pending, enabled: bool) -> Item {
    let choices: Vec<(u32, String)> = identity
        .groups
        .iter()
        .map(|(id, name)| (*id, account(name.as_deref(), *id)))
        .collect();
    let chosen = choices.iter().find(|(id, _)| Some(*id) == pending.group);
    let current = entries
        .iter()
        .map(|(_, u)| account(u.group.as_deref(), u.gid));
    Item::Choice {
        label: crate::t("props.group").to_owned(),
        value: chosen.map_or_else(|| shared(current), |(_, text)| text.clone()),
        choices,
        enabled,
        hint: None,
    }
}

fn check(modes: &[u32], bit: u32, pending: &Pending) -> Check {
    Check {
        bit,
        state: pending.state(modes, bit),
    }
}

fn matrix(modes: &[u32], folders: bool, pending: &Pending, enabled: bool) -> Item {
    let execute = if folders {
        "props.enter"
    } else {
        "props.execute"
    };
    let columns = ["props.read", "props.write", execute]
        .map(|key| crate::t(key).to_owned())
        .to_vec();
    let rows = CLASSES.map(|(key, shift)| {
        let cells = RIGHTS.map(|right| check(modes, right << shift, pending));
        (crate::t(key).to_owned(), cells.to_vec())
    });
    Item::Matrix {
        columns,
        rows: rows.to_vec(),
        enabled,
    }
}

fn special_bits(modes: &[u32], pending: &Pending, enabled: bool) -> Item {
    let checks = SPECIAL.map(|(key, bit)| (crate::t(key).to_owned(), check(modes, bit, pending)));
    Item::Checks {
        checks: checks.to_vec(),
        enabled,
    }
}

/// With several entries the type letter differs, so only the nine bits are compared.
fn symbolic_row(entries: &[Entry], pending: &Pending) -> Item {
    let after = |mode: u32| pending.mode.apply(mode);
    let text = match entries {
        [(meta, unix)] => symbolic(meta.kind, after(unix.mode)),
        _ => shared(
            modes(entries)
                .into_iter()
                .map(|mode| symbolic(EntryKind::File, after(mode)).split_off(1)),
        ),
    };
    mono("props.symbolic", text)
}

/// Offered when a folder is selected.
fn recursion(entries: &[Entry], pending: &Pending, enabled: bool) -> Option<Item> {
    let folders = entries
        .iter()
        .filter(|(meta, _)| meta.kind == EntryKind::Dir)
        .count();
    if folders == 0 {
        return None;
    }
    let key = if entries.len() == 1 {
        "props.recursive"
    } else {
        "props.recursive_many"
    };
    Some(Item::Toggle {
        label: crate::t(key).to_owned(),
        checked: pending.recursive,
        enabled,
    })
}

/// Read-only: fx edits the permission bits, not the list.
fn acl(meta: &EntryMeta) -> Vec<Item> {
    if meta.acl.is_empty() {
        return Vec::new();
    }
    std::iter::once(heading("props.acl"))
        .chain(
            meta.acl
                .iter()
                .map(|entry| row(entry.who.clone(), entry.perms.clone())),
        )
        .collect()
}

/// SELinux is a Linux notion, so other systems show nothing.
fn security_context(meta: &EntryMeta) -> Vec<Item> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let context = meta
        .selinux
        .clone()
        .unwrap_or_else(|| crate::t("props.selinux_off").to_owned());
    vec![
        heading("props.security_context"),
        value("props.selinux", context),
    ]
}
