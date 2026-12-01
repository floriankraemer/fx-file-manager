//! The combined summary of several selected entries.

use super::general::{contents_text, counting, size_text, time_text, unreadable_note, volume};
use super::model::{Item, heading, mono, note, row, value};
use super::permissions::{account, matrix, special_bits};
use super::subject::Subject;
use super::totals::Totals;
use crate::format::{format_number, format_size};
use fx_core::EntryKind;
use fx_core::meta::{EntryMeta, UnixMeta, octal, symbolic};
use std::path::Path;

// ponytail: the list is for orientation; virtualize it if people want every name of a huge selection.
const LISTED: usize = 100;

/// `totals` has one entry per subject; only folders ever count something.
pub(super) fn general(subjects: &[Subject], totals: &[Totals], done: bool) -> Vec<Item> {
    let metas = readable(subjects);
    let sum = Totals::sum(totals, done);
    let dirs = subjects.iter().filter(|s| s.is_dir()).count() as u64;
    let files = subjects.len() as u64 - dirs;
    let count = crate::tn("props.items", subjects.len() as u64, &[]);
    let mut items = vec![
        value("props.selection", count),
        value("props.contains", contents_text(files, dirs)),
        value("props.types", types(subjects)),
        mono("props.location", shared(subjects.iter().map(location))),
    ];
    items.extend(failures(subjects));
    items.extend(sizes(&metas, sum, files, dirs));
    items.extend(dates(&metas));
    if let Some(first) = metas.first() {
        let same = metas.iter().all(|m| m.volume == first.volume);
        items.extend(same.then(|| volume(&first.volume)).into_iter().flatten());
    }
    items.push(heading("props.items_heading"));
    items.extend(listed(subjects, totals, done));
    items
}

fn readable(subjects: &[Subject]) -> Vec<&EntryMeta> {
    subjects
        .iter()
        .filter_map(|s| s.meta.as_ref().ok())
        .collect()
}

fn location(subject: &Subject) -> String {
    let dir = subject.path.parent().unwrap_or(Path::new(""));
    dir.display().to_string()
}

/// The common value, or "(mixed)".
fn shared(mut values: impl Iterator<Item = String>) -> String {
    let first = values.next().unwrap_or_default();
    match values.all(|v| v == first) {
        true => first,
        false => crate::t("props.mixed").to_owned(),
    }
}

/// `Folder (2), SH file`, in the order first met.
fn types(subjects: &[Subject]) -> String {
    let mut counts: Vec<(&str, u64)> = Vec::new();
    for subject in subjects {
        let name = subject.type_text.as_str();
        match counts.iter_mut().find(|(n, _)| *n == name) {
            Some((_, count)) => *count += 1,
            None => counts.push((name, 1)),
        }
    }
    let texts: Vec<String> = counts
        .into_iter()
        .map(|(name, count)| match count {
            1 => name.to_owned(),
            _ => format!("{name} ({})", format_number(count)),
        })
        .collect();
    texts.join(", ")
}

fn failures(subjects: &[Subject]) -> Option<Item> {
    let failed: Vec<&Subject> = subjects.iter().filter(|s| s.meta.is_err()).collect();
    let first = failed.first()?;
    let error = first.meta.as_ref().err()?;
    let text = crate::tn(
        "props.cannot_read_many",
        failed.len() as u64,
        &[("name", &first.name()), ("error", error)],
    );
    Some(note(text, true))
}

fn sizes(metas: &[&EntryMeta], sum: Totals, files: u64, dirs: u64) -> Vec<Item> {
    let own_bytes: u64 = metas
        .iter()
        .filter(|m| m.kind == EntryKind::File)
        .map(|m| m.len)
        .sum();
    let pending = !sum.done;
    let mut items = vec![
        heading("props.size_heading"),
        value(
            "props.total_size",
            counting(size_text(own_bytes + sum.bytes), pending),
        ),
    ];
    let own_disk: Option<u64> = metas.iter().map(|m| m.size_on_disk).sum();
    if let Some(own) = own_disk {
        let text = counting(format_size(own + sum.on_disk), pending);
        items.push(value("props.size_on_disk", text));
    }
    let all = contents_text(files + sum.files, dirs + sum.dirs);
    items.push(value("props.including_folders", all));
    items.extend(unreadable_note(sum));
    items
}

fn dates(metas: &[&EntryMeta]) -> Vec<Item> {
    let modified = || metas.iter().filter_map(|m| m.modified);
    vec![
        heading("props.dates"),
        value("props.oldest", time_text(modified().min())),
        value("props.newest", time_text(modified().max())),
    ]
}

fn listed(subjects: &[Subject], totals: &[Totals], done: bool) -> Vec<Item> {
    let mut items: Vec<Item> = subjects
        .iter()
        .zip(totals)
        .take(LISTED)
        .map(|(subject, totals)| row(subject.name(), item_size(subject, *totals, done)))
        .collect();
    let more = subjects.len().saturating_sub(LISTED);
    if more > 0 {
        let text = crate::tr("dialog.delete.more", &[("n", &format_number(more as u64))]);
        items.push(note(text, false));
    }
    items
}

fn item_size(subject: &Subject, totals: Totals, done: bool) -> String {
    match &subject.meta {
        Ok(meta) if meta.kind == EntryKind::Dir => counting(format_size(totals.bytes), !done),
        Ok(meta) => format_size(meta.len),
        Err(error) => error.clone(),
    }
}

/// Empty unless every readable entry has Unix permissions that its file system stores.
pub(super) fn permissions(subjects: &[Subject]) -> Vec<Item> {
    let metas = readable(subjects);
    let unix: Option<Vec<(&EntryMeta, &UnixMeta)>> = metas
        .iter()
        .map(|m| {
            let unix = m.unix.as_ref().filter(|_| m.volume.stores_permissions);
            unix.map(|u| (*m, u))
        })
        .collect();
    let Some(unix) = unix.filter(|u| !u.is_empty()) else {
        return Vec::new();
    };
    let modes: Vec<u32> = unix.iter().map(|(_, u)| u.mode).collect();
    let folders = unix.iter().all(|(m, _)| m.kind == EntryKind::Dir);
    let owners = unix.iter().map(|(_, u)| account(u.owner.as_deref(), u.uid));
    let groups = unix.iter().map(|(_, u)| account(u.group.as_deref(), u.gid));
    vec![
        heading("props.ownership"),
        value("props.owner", shared(owners)),
        value("props.group", shared(groups)),
        heading("props.access"),
        matrix(&modes, folders),
        mono("props.octal", shared(modes.iter().map(|&m| octal(m)))),
        mono(
            "props.symbolic",
            // The type letter differs between files and folders; the nine bits are what is compared.
            shared(
                modes
                    .iter()
                    .map(|&m| symbolic(EntryKind::File, m).split_off(1)),
            ),
        ),
        heading("props.special_bits"),
        special_bits(&modes),
    ]
}
