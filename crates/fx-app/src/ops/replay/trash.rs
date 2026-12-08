//! Undo and redo through the OS trash: items go there and come back, never replacing anything.

use super::{Step, problem};
use crate::ops::{display_name, parents};
use crate::recycle::{TrashBackend, TrashRef, Trashed};
use crate::undo::{Created, UndoEntry};
use std::fs;
use std::io;
use std::path::PathBuf;

/// Puts the items back where they were. `wrap` builds the entry that sends them to the trash again.
pub(super) fn restore(
    items: &[TrashRef],
    backend: &dyn TrashBackend,
    wrap: fn(Vec<Created>) -> UndoEntry,
) -> Step {
    let mut step = Step {
        total: items.len(),
        touched: parents(items.iter().map(|item| item.original.as_path())),
        ..Step::default()
    };
    let (free, taken): (Vec<TrashRef>, Vec<TrashRef>) = items
        .iter()
        .cloned()
        .partition(|item| fs::symlink_metadata(&item.original).is_err());
    for item in &taken {
        step.fail(problem(
            &item.original,
            &io::ErrorKind::AlreadyExists.into(),
        ));
    }
    let mut restored = Vec::new();
    for (item, result) in free.iter().zip(backend.restore(&free)) {
        match result {
            Ok(()) => {
                step.done += 1;
                restored.extend(Created::of(&item.original));
            }
            Err(err) => step.fail(problem(&item.original, &err)),
        }
    }
    step.selected = restored
        .iter()
        .map(|created| created.path.clone())
        .collect();
    step.undo = (!restored.is_empty()).then(|| wrap(restored));
    step
}

/// Sends the items to the trash if they are still as they were. `wrap` builds the entry that restores them.
pub(super) fn trash(
    items: &[Created],
    backend: &dyn TrashBackend,
    wrap: fn(Vec<TrashRef>) -> UndoEntry,
) -> Step {
    let mut step = Step {
        total: items.len(),
        touched: parents(items.iter().map(|created| created.path.as_path())),
        ..Step::default()
    };
    let ready = untouched(items, &mut step);
    let mut found = Vec::new();
    for (path, result) in ready.iter().zip(backend.trash(&ready)) {
        match result {
            Ok(trashed) => {
                step.done += 1;
                step.removed.push(path.clone());
                keep(trashed, &mut found, &mut step);
            }
            Err(err) => step.fail(problem(path, &err)),
        }
    }
    step.undo = (!step.unreliable && !found.is_empty()).then(|| wrap(found));
    step
}

fn keep(trashed: Trashed, found: &mut Vec<TrashRef>, step: &mut Step) {
    match trashed {
        Trashed::Found(item) => found.push(item),
        Trashed::Unreliable => step.unreliable = true,
    }
}

/// The paths whose item is exactly as it was recorded; the others are reported and left alone.
fn untouched(items: &[Created], step: &mut Step) -> Vec<PathBuf> {
    let mut ready = Vec::new();
    for item in items {
        match check(item) {
            Ok(()) => ready.push(item.path.clone()),
            Err(message) => step.fail(message),
        }
    }
    ready
}

fn check(item: &Created) -> Result<(), String> {
    let meta = fs::symlink_metadata(&item.path).map_err(|err| problem(&item.path, &err))?;
    if meta.len() == item.size && meta.modified().ok() == item.mtime {
        return Ok(());
    }
    Err(crate::tr(
        "undo.changed",
        &[("name", &display_name(&item.path))],
    ))
}
