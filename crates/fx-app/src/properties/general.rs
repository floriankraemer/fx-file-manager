//! The General tab of a single entry.

use super::model::{Item, heading, mono, note, value};
use super::subject::Subject;
use super::totals::Totals;
use crate::format::{format_number, format_size, format_time_seconds};
use fx_core::EntryKind;
use fx_core::meta::{EntryMeta, Failure, Space, Volume};
use std::time::SystemTime;

pub(super) fn items(
    subject: &Subject,
    meta: &EntryMeta,
    totals: Totals,
    failures: &[Failure],
) -> Vec<Item> {
    let mut items = identity(subject, meta);
    items.extend(sizes(meta, totals, failures));
    items.push(heading("props.dates"));
    items.push(value("prop.created", time_text(meta.created)));
    items.push(value("prop.modified", time_text(meta.modified)));
    items.push(value("props.accessed", time_text(meta.accessed)));
    items.extend(volume(&meta.volume));
    items
}

fn identity(subject: &Subject, meta: &EntryMeta) -> Vec<Item> {
    let name = subject.name();
    let location = subject.path.parent();
    // A root has no parent and cannot be renamed.
    let name_row = match location {
        Some(_) => Item::Name {
            label: crate::t("prop.name").to_owned(),
            value: name,
        },
        None => value("prop.name", name),
    };
    let mut items = vec![name_row, value("prop.type", subject.type_text.clone())];
    if let Some(target) = &meta.link_target {
        items.push(mono("props.link_target", target.display().to_string()));
    }
    if let Some(app) = &subject.opens_with {
        items.push(value("props.opens_with", app.clone()));
    }
    if let Some(dir) = location {
        items.push(mono("props.location", dir.display().to_string()));
    }
    items.push(mono("props.full_path", subject.path.display().to_string()));
    items
}

fn sizes(meta: &EntryMeta, totals: Totals, failures: &[Failure]) -> Vec<Item> {
    let is_dir = meta.kind == EntryKind::Dir;
    let (bytes, on_disk) = if is_dir {
        let own = meta.size_on_disk;
        (totals.bytes, own.map(|own| own + totals.on_disk))
    } else {
        (meta.len, meta.size_on_disk)
    };
    let pending = is_dir && !totals.done;
    let mut items = vec![
        heading("props.size_heading"),
        value("prop.size", counting(size_text(bytes), pending)),
    ];
    if let Some(on_disk) = on_disk {
        let text = counting(format_size(on_disk), pending);
        items.push(value("props.size_on_disk", text));
    }
    if is_dir {
        let text = contents_text(totals.files, totals.dirs);
        let text = match pending {
            true => crate::tr("props.calculating_items", &[("contents", &text)]),
            false => text,
        };
        items.push(value("props.contains", text));
    }
    items.extend(unreadable_items(totals, failures));
    items
}

pub(super) fn counting(size: String, pending: bool) -> String {
    match pending {
        true => crate::tr("props.calculating_size", &[("size", &size)]),
        false => size,
    }
}

/// The error note, then which entries failed and why.
pub(super) fn unreadable_items(totals: Totals, failures: &[Failure]) -> Vec<Item> {
    if totals.unreadable == 0 {
        return Vec::new();
    }
    let mut items = vec![note(
        crate::tn("props.unreadable", totals.unreadable, &[]),
        true,
    )];
    if !failures.is_empty() {
        items.push(failure_table(failures));
    }
    let more = totals.unreadable.saturating_sub(failures.len() as u64);
    if more > 0 && !failures.is_empty() {
        let text = crate::tr("dialog.delete.more", &[("n", &format_number(more))]);
        items.push(note(text, false));
    }
    items
}

fn failure_table(failures: &[Failure]) -> Item {
    let rows = failures
        .iter()
        .map(|f| (f.path.display().to_string(), f.error.clone()))
        .collect();
    Item::Failures { rows }
}

/// `2.4 KB (2,458 bytes)`.
pub(super) fn size_text(bytes: u64) -> String {
    crate::tn("prop.size_value", bytes, &[("size", &format_size(bytes))])
}

pub(super) fn contents_text(files: u64, dirs: u64) -> String {
    let count = |key, n: u64| crate::tn(key, n, &[("count", &format_number(n))]);
    format!(
        "{}, {}",
        count("props.files", files),
        count("props.folders", dirs)
    )
}

pub(super) fn time_text(time: Option<SystemTime>) -> String {
    time.map_or_else(|| "—".to_owned(), format_time_seconds)
}

pub(super) fn volume(volume: &Volume) -> Vec<Item> {
    let fs = volume
        .fs
        .as_ref()
        .map(|fs| value("props.file_system", fs.clone()));
    let space = volume
        .space
        .map(|space| value("props.free_space", space_text(space)));
    let rows: Vec<Item> = fs.into_iter().chain(space).collect();
    if rows.is_empty() {
        return rows;
    }
    std::iter::once(heading("props.volume"))
        .chain(rows)
        .collect()
}

fn space_text(space: Space) -> String {
    crate::tr(
        "props.free_of",
        &[
            ("free", &format_size(space.free)),
            ("total", &format_size(space.total)),
        ],
    )
}
