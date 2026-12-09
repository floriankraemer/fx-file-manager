use super::super::edit::Pending;
use super::super::model::{Item, Tab, Tri};
use super::super::subject::Subject;
use super::super::totals::Totals;
use super::super::{permissions, tabs};
use fx_core::EntryKind;
use fx_core::meta::{EntryMeta, Identity, Mount, Space, UnixMeta, Volume};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

pub(super) fn unix(mode: u32) -> UnixMeta {
    UnixMeta {
        mode,
        uid: 1000,
        gid: 33,
        owner: Some("alex".into()),
        group: Some("www".into()),
        inode: 42,
        links: 2,
        block_size: 4096,
    }
}

pub(super) fn mount() -> Mount {
    Mount {
        mount_point: "/".into(),
        device: "259:2".into(),
        fs_type: "ext4".into(),
        source: "/dev/nvme0n1p2".into(),
        options: "rw,relatime".into(),
    }
}

pub(super) fn meta(kind: EntryKind) -> EntryMeta {
    EntryMeta {
        kind,
        len: 2458,
        size_on_disk: Some(4096),
        modified: Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
        created: None,
        accessed: Some(UNIX_EPOCH),
        link_target: None,
        unix: Some(unix(0o100_755)),
        volume: Volume {
            fs: Some("ext4".into()),
            space: Some(Space {
                free: 1024,
                total: 2048,
            }),
            mount: Some(mount()),
            stores_permissions: true,
        },
        xattrs: Vec::new(),
        acl: Vec::new(),
        selinux: None,
        windows: None,
        mac: None,
    }
}

pub(super) fn subject(path: &str, meta: EntryMeta) -> Subject {
    Subject {
        path: PathBuf::from(path),
        meta: Ok(meta),
        type_text: "Text".into(),
        opens_with: None,
    }
}

pub(super) fn unreadable(path: &str) -> Subject {
    Subject {
        path: PathBuf::from(path),
        meta: Err("Permission denied".into()),
        type_text: "Other".into(),
        opens_with: None,
    }
}

pub(super) fn done(files: u64, dirs: u64, bytes: u64) -> Totals {
    Totals {
        files,
        dirs,
        bytes,
        on_disk: 8192,
        unreadable: 0,
        done: true,
    }
}

/// The value of the row labelled with the text of `key`.
pub(super) fn value_of(items: &[Item], key: &'static str) -> Option<String> {
    labelled(items, crate::t(key))
}

pub(super) fn labelled(items: &[Item], wanted: &str) -> Option<String> {
    items.iter().find_map(|item| match item {
        Item::Name { label, value }
        | Item::Value { label, value, .. }
        | Item::Choice { label, value, .. }
        | Item::Octal { label, value, .. }
            if label == wanted =>
        {
            Some(value.clone())
        }
        _ => None,
    })
}

pub(super) fn has_heading(items: &[Item], key: &'static str) -> bool {
    items.contains(&Item::Heading(crate::t(key).to_owned()))
}

pub(super) fn notes(items: &[Item]) -> Vec<(String, bool)> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Note { text, error } => Some((text.clone(), *error)),
            _ => None,
        })
        .collect()
}

/// The owner of [`unix`] entries, member of their group.
pub(super) fn me() -> Identity {
    Identity {
        uid: 1000,
        groups: vec![(33, Some("www".into())), (1000, Some("alex".into()))],
    }
}

pub(super) fn permissions_of(meta: &EntryMeta) -> Vec<Item> {
    selection_permissions(&[subject("/p/x", meta.clone())])
}

pub(super) fn selection_permissions(subjects: &[Subject]) -> Vec<Item> {
    permissions::items(subjects, &me(), &Pending::default())
}

pub(super) fn built_tabs(subjects: &[Subject], totals: &[Totals], done: bool) -> Vec<Tab> {
    tabs::build(&tabs::Content {
        failures: &[],
        subjects,
        totals,
        done,
        identity: &me(),
        pending: &Pending::default(),
        sharing: None,
    })
}

/// Column names and the states of the permission grid.
pub(super) fn matrix(items: &[Item]) -> (Vec<String>, Vec<Vec<Tri>>) {
    let found = items.iter().find_map(|item| match item {
        Item::Matrix { columns, rows, .. } => {
            let states = rows
                .iter()
                .map(|(_, cells)| cells.iter().map(|c| c.state).collect());
            Some((columns.clone(), states.collect()))
        }
        _ => None,
    });
    found.expect("no matrix")
}

pub(super) fn special(items: &[Item]) -> Vec<Tri> {
    let found = items.iter().find_map(|item| match item {
        Item::Checks { checks, .. } => Some(checks.iter().map(|(_, c)| c.state).collect()),
        _ => None,
    });
    found.expect("no checks")
}
