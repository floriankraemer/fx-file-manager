//! The Permissions tab, read-only. Empty where the platform has no Unix permissions.

use super::model::{Item, Tri, heading, mono, note, row, value};
use fx_core::EntryKind;
use fx_core::meta::{EntryMeta, UnixMeta, octal, symbolic};

/// Right shifts of the owner, group and others bit triplets.
const CLASSES: [(&str, u32); 3] = [("props.owner", 6), ("props.group", 3), ("props.others", 0)];
const RIGHTS: [u32; 3] = [4, 2, 1];
const SPECIAL: [(&str, u32); 3] = [
    ("props.setuid", 0o4000),
    ("props.setgid", 0o2000),
    ("props.sticky", 0o1000),
];

pub(super) fn items(meta: &EntryMeta) -> Vec<Item> {
    let Some(unix) = &meta.unix else {
        return Vec::new();
    };
    if !meta.volume.stores_permissions {
        return from_mount_options(meta, unix);
    }
    let mut items = vec![
        heading("props.ownership"),
        value("props.owner", account(unix.owner.as_deref(), unix.uid)),
        value("props.group", account(unix.group.as_deref(), unix.gid)),
        heading("props.access"),
        matrix(&[unix.mode], meta.kind == EntryKind::Dir),
        mono("props.octal", octal(unix.mode)),
        mono("props.symbolic", symbolic(meta.kind, unix.mode)),
        heading("props.special_bits"),
        special_bits(&[unix.mode]),
    ];
    items.extend(acl(meta));
    items.extend(security_context(meta));
    items
}

fn from_mount_options(meta: &EntryMeta, unix: &UnixMeta) -> Vec<Item> {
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

/// On when every mode has the bit, off when none has.
pub(super) fn shared_bit(modes: &[u32], bit: u32) -> Tri {
    let set = modes.iter().filter(|&&mode| mode & bit != 0).count();
    match set {
        0 => Tri::Off,
        n if n == modes.len() => Tri::On,
        _ => Tri::Mixed,
    }
}

pub(super) fn matrix(modes: &[u32], folders: bool) -> Item {
    let execute = if folders {
        "props.enter"
    } else {
        "props.execute"
    };
    let columns = ["props.read", "props.write", execute]
        .map(|key| crate::t(key).to_owned())
        .to_vec();
    let rows = CLASSES.map(|(key, shift)| {
        let cells = RIGHTS.map(|right| shared_bit(modes, right << shift));
        (crate::t(key).to_owned(), cells.to_vec())
    });
    Item::Matrix {
        columns,
        rows: rows.to_vec(),
    }
}

pub(super) fn special_bits(modes: &[u32]) -> Item {
    let checks = SPECIAL.map(|(key, bit)| (crate::t(key).to_owned(), shared_bit(modes, bit)));
    Item::Checks(checks.to_vec())
}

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
