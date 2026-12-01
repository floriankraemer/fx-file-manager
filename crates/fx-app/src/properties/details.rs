//! The Details tab: what the file system knows about one entry.

use super::model::{Item, heading, mono, row, value};
use fx_core::meta::{EntryMeta, Mount, Xattr};

pub(super) fn items(meta: &EntryMeta) -> Vec<Item> {
    let Some(unix) = &meta.unix else {
        return Vec::new();
    };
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
