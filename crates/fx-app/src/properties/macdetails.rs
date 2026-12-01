//! The Details tab of a macOS entry.

use super::model::{Item, Press, heading, mono, value};
use crate::format::format_time_seconds;
use fx_core::meta::{MacMeta, MacVolume, Quarantine, UnixMeta};

/// `others` are the rows of the attributes that are not decoded, under their heading.
pub(super) fn items(unix: &UnixMeta, mac: &MacMeta, others: Vec<Item>) -> Vec<Item> {
    let mut items = vec![
        heading("props.file_system"),
        value("props.inode", unix.inode.to_string()),
    ];
    let volume = mac.volume.as_ref();
    items.extend(volume.map(|v| value("props.volume", volume_text(v))));
    items.push(value("props.hard_links", unix.links.to_string()));
    let type_id = mac.type_id.as_ref();
    items.extend(type_id.map(|id| mono("props.type_id", id.clone())));
    items.extend(extended(mac, others));
    items
}

/// `Macintosh HD (/)`.
fn volume_text(volume: &MacVolume) -> String {
    let point = volume.mount_point.display().to_string();
    match &volume.name {
        Some(name) => format!("{name} ({point})"),
        None => point,
    }
}

/// The decoded attributes first, then the rest under their own names.
fn extended(mac: &MacMeta, others: Vec<Item>) -> Vec<Item> {
    let origins = mac.where_from.iter();
    let mut items: Vec<Item> = origins
        .map(|from| value("props.where_from", from.clone()))
        .collect();
    if !mac.tags.is_empty() {
        items.push(value("props.tags", mac.tags.join(", ")));
    }
    let mark = mac.quarantine.as_ref();
    items.extend(mark.map(|q| value("props.quarantine", quarantine_text(q))));
    // The heading of the other attributes also covers the decoded ones.
    items.extend(others.into_iter().skip(1));
    if !items.is_empty() {
        items.insert(0, heading("props.xattrs"));
    }
    if mark.is_some() {
        let label = crate::t("props.remove_quarantine").to_owned();
        items.push(Item::Buttons(vec![(Press::RemoveQuarantine, label, true)]));
    }
    items
}

/// `Downloaded by Safari, 2026-11-28 10:00:00`, with whatever the mark tells.
fn quarantine_text(quarantine: &Quarantine) -> String {
    let date = quarantine.time.map(format_time_seconds);
    match (&quarantine.agent, date) {
        (Some(app), Some(date)) => {
            crate::tr("props.quarantine_by_at", &[("app", app), ("date", &date)])
        }
        (Some(app), None) => crate::tr("props.quarantine_by", &[("app", app)]),
        (None, Some(date)) => crate::tr("props.quarantine_at", &[("date", &date)]),
        (None, None) => crate::t("props.quarantine_unknown").to_owned(),
    }
}
