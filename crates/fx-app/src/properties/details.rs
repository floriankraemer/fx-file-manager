//! The Details tab: what the file system knows about one entry.

use super::macdetails;
use super::model::{Item, Press, heading, mono, row, value};
use crate::format::format_size;
use fx_core::meta::{
    EntryMeta, Mount, Stream, UnixMeta, VersionInfo, WinMeta, WinVolume, Xattr, ZONE_STREAM,
};

/// The zones Windows numbers from 0.
const ZONES: [&str; 5] = [
    "props.zone.machine",
    "props.zone.intranet",
    "props.zone.trusted",
    "props.zone.internet",
    "props.zone.restricted",
];

pub(super) fn items(meta: &EntryMeta) -> Vec<Item> {
    match (&meta.unix, &meta.windows) {
        (Some(unix), _) => match &meta.mac {
            Some(mac) => macdetails::items(unix, mac, attributes(&meta.xattrs)),
            None => unix_items(meta, unix),
        },
        (None, Some(windows)) => windows_items(windows),
        (None, None) => Vec::new(),
    }
}

fn unix_items(meta: &EntryMeta, unix: &UnixMeta) -> Vec<Item> {
    let mount = meta.volume.mount.as_ref();
    let mut items = vec![
        heading("props.file_system"),
        value("props.inode", unix.inode.to_string()),
    ];
    items.extend(mount.map(device));
    items.push(value("props.hard_links", unix.links.to_string()));
    items.push(value("props.block_size", unix.block_size.to_string()));
    if let Some(mount) = mount {
        let point = mount.mount_point.display().to_string();
        items.push(value("props.mount_point", point));
        items.push(mono("props.mount_options", mount.options.clone()));
    }
    items.extend(attributes(&meta.xattrs));
    items
}

/// `/dev/nvme0n1p2 (259:2)`.
fn device(mount: &Mount) -> Item {
    value(
        "props.device",
        format!("{} ({})", mount.source, mount.device),
    )
}

fn attributes(xattrs: &[Xattr]) -> Vec<Item> {
    if xattrs.is_empty() {
        return Vec::new();
    }
    std::iter::once(heading("props.xattrs"))
        .chain(
            xattrs
                .iter()
                .map(|x| row(x.name.clone(), attribute_text(&x.value))),
        )
        .collect()
}

/// Binary values are only counted.
fn attribute_text(value: &[u8]) -> String {
    match std::str::from_utf8(value) {
        Ok(text) if !text.contains('\0') => text.to_owned(),
        _ => crate::tn("props.binary", value.len() as u64, &[]),
    }
}

fn windows_items(windows: &WinMeta) -> Vec<Item> {
    let mut items = vec![heading("props.file_system")];
    let id = windows.file_id;
    items.extend(id.map(|id| mono("props.file_id", format!("0x{id:016X}"))));
    let volume_row = |v| value("props.volume", volume_text(v));
    items.extend(windows.volume.as_ref().map(volume_row));
    let links = windows.links;
    items.extend(links.map(|n| value("props.hard_links", n.to_string())));
    let short = windows.short_name.as_ref();
    items.extend(short.map(|name| mono("props.short_name", name.clone())));
    items.extend(windows.version.iter().flat_map(version));
    items.extend(streams(&windows.streams));
    items
}

/// `OS (C:), serial 8C1F-22A0`.
fn volume_text(volume: &WinVolume) -> String {
    let drive = volume.root.trim_end_matches('\\');
    let name = match volume.label.is_empty() {
        true => drive.to_owned(),
        false => format!("{} ({drive})", volume.label),
    };
    let serial = format!("{:04X}-{:04X}", volume.serial >> 16, volume.serial & 0xffff);
    crate::tr(
        "props.volume_serial",
        &[("volume", &name), ("serial", &serial)],
    )
}

fn version(info: &VersionInfo) -> Vec<Item> {
    let fields = [
        ("props.product", &info.product),
        ("props.version", &info.version),
        ("props.company", &info.company),
    ];
    let rows = fields
        .into_iter()
        .filter_map(|(key, text)| Some(value(key, text.clone()?)));
    let rows: Vec<Item> = rows.collect();
    if rows.is_empty() {
        return rows;
    }
    std::iter::once(heading("props.version_info"))
        .chain(rows)
        .collect()
}

fn streams(streams: &[Stream]) -> Vec<Item> {
    if streams.is_empty() {
        return Vec::new();
    }
    let mut items = vec![heading("props.streams")];
    items.extend(streams.iter().map(|s| row(s.name.clone(), stream_text(s))));
    if streams.iter().any(|s| s.name == ZONE_STREAM) {
        let label = crate::t("props.unblock").to_owned();
        items.push(Item::Buttons(vec![(Press::Unblock, label, true)]));
    }
    items
}

/// The zone of a download mark, else the size.
fn stream_text(stream: &Stream) -> String {
    let Some(id) = stream.zone else {
        return format_size(stream.size);
    };
    let name = ZONES.get(id as usize).map(|key| crate::t(key));
    let number = format!("ZoneId={id}");
    match name {
        Some(name) => format!("{name} ({number})"),
        None => number,
    }
}
