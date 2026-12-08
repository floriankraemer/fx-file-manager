//! Takes an entry back (or forward again): the one function behind both undo and redo.

use super::{
    Notice, Outcome, bulk_failed, display_name, execute, first_existing_target, parents, plain,
};
use crate::recycle::{TrashBackend, TrashRef};
use crate::undo::{Created, Direction, UndoEntry};
use fx_core::{
    ConflictPolicy, FileSystem, Item, Op, Overrides, Request, TransferHandle, rename_no_replace,
};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

mod remote;
mod trash;

/// What a replay achieved. `undo` is the entry that takes it back again, for what succeeded only.
#[derive(Default)]
struct Step {
    done: usize,
    total: usize,
    first_problem: Option<String>,
    touched: Vec<PathBuf>,
    selected: Vec<PathBuf>,
    removed: Vec<PathBuf>,
    undo: Option<UndoEntry>,
    /// Items went to the trash but cannot be told apart from others there, so no way back is kept.
    unreliable: bool,
}

impl Step {
    fn fail(&mut self, message: String) {
        self.first_problem.get_or_insert(message);
    }
}

/// Performs the opposite of `entry`, never replacing anything, and reports the entry for the way back.
pub(crate) fn apply(
    entry: &UndoEntry,
    direction: Direction,
    backend: &dyn TrashBackend,
) -> Outcome {
    let label = replay_label(entry, direction);
    let step = match entry {
        UndoEntry::Rename { from, to } => rename_back(entry, from, to, rename_no_replace),
        UndoEntry::BulkRename { pairs } => match bulk_back(entry, pairs) {
            Ok(step) => step,
            Err(notice) => return outcome(Step::default(), notice),
        },
        UndoEntry::CreatedFolder { path } => {
            remove_folder(entry, path, |path| fs::remove_dir(path))
        }
        UndoEntry::RemovedFolder { path } => {
            recreate_folder(entry, path, |path| fs::create_dir(path))
        }
        UndoEntry::Moved { pairs } => move_back(entry, pairs, restore),
        UndoEntry::Trashed { items } => trash::restore(items, backend, restored),
        UndoEntry::Restored { items } => trash::trash(items, backend, trashed),
        UndoEntry::Copied { created } => trash::trash(created, backend, trashed_copies),
        UndoEntry::TrashedCopies { items } => trash::restore(items, backend, copied),
    };
    let mut notice = notice_for(&step, direction, &label);
    if step.unreliable {
        notice.text = format!("{} {}", notice.text, crate::t("undo.unreliable"));
    }
    outcome(step, notice)
}

/// Like [`apply`], for an entry on a server, through the file system of its connection.
pub(crate) fn apply_remote(
    entry: &UndoEntry,
    direction: Direction,
    fs: &dyn FileSystem,
) -> Outcome {
    let label = replay_label(entry, direction);
    let step = remote::replay(entry, fs);
    let notice = notice_for(&step, direction, &label);
    outcome(step, notice)
}

fn restored(items: Vec<Created>) -> UndoEntry {
    UndoEntry::Restored { items }
}

fn copied(created: Vec<Created>) -> UndoEntry {
    UndoEntry::Copied { created }
}

fn trashed(items: Vec<TrashRef>) -> UndoEntry {
    UndoEntry::Trashed { items }
}

fn trashed_copies(items: Vec<TrashRef>) -> UndoEntry {
    UndoEntry::TrashedCopies { items }
}

fn replay_label(entry: &UndoEntry, direction: Direction) -> String {
    match direction {
        Direction::Undo => entry.label(),
        Direction::Redo => entry.redo_label(),
    }
}

fn outcome(step: Step, notice: Notice) -> Outcome {
    Outcome {
        notice,
        touched: step.touched,
        created: None,
        selected: step.selected,
        removed: step.removed,
        undo: step.undo,
    }
}

fn notice_for(step: &Step, direction: Direction, label: &str) -> Notice {
    let Some(problem) = &step.first_problem else {
        let key = match direction {
            Direction::Undo => "undo.undone",
            Direction::Redo => "undo.redone",
        };
        return Notice::info(crate::tr(key, &[("label", label)]));
    };
    if step.done == 0 {
        let key = match direction {
            Direction::Undo => "undo.failed",
            Direction::Redo => "undo.redo_failed",
        };
        return Notice::error(crate::tr(key, &[("label", label), ("error", problem)]));
    }
    let key = match direction {
        Direction::Undo => "undo.partial",
        Direction::Redo => "undo.redo_partial",
    };
    Notice::error(crate::tr(
        key,
        &[
            ("done", &step.done.to_string()),
            ("total", &step.total.to_string()),
            ("label", label),
            ("error", problem),
        ],
    ))
}

fn problem(path: &Path, err: &io::Error) -> String {
    format!("{}: {}", display_name(path), plain(err))
}

fn single(entry: &UndoEntry, result: Result<(), String>, paths: [&Path; 2]) -> Step {
    let ok = result.is_ok();
    Step {
        done: usize::from(ok),
        total: 1,
        first_problem: result.err(),
        touched: parents(paths),
        undo: entry.mirrored().filter(|_| ok),
        ..Step::default()
    }
}

fn rename_back(
    entry: &UndoEntry,
    from: &Path,
    to: &Path,
    rename: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Step {
    let result = rename(to, from).map_err(|err| problem(to, &err));
    let mut step = single(entry, result, [from, to]);
    if step.done == 1 {
        step.selected.push(from.to_path_buf());
    }
    step
}

fn bulk_back(entry: &UndoEntry, pairs: &[(PathBuf, PathBuf)]) -> Result<Step, Notice> {
    let inverse: Vec<(PathBuf, PathBuf)> = pairs
        .iter()
        .rev()
        .map(|(a, b)| (b.clone(), a.clone()))
        .collect();
    if let Some(existing) = first_existing_target(&inverse) {
        let name = display_name(existing);
        return Err(Notice::error(crate::tr(
            "notice.exists",
            &[("name", &name)],
        )));
    }
    execute(&inverse).map_err(|failure| bulk_failed(&failure))?;
    Ok(Step {
        done: pairs.len(),
        total: pairs.len(),
        touched: parents(pairs.iter().map(|(from, _)| from.as_path())),
        selected: inverse.iter().map(|(_, to)| to.clone()).collect(),
        undo: entry.mirrored(),
        ..Step::default()
    })
}

fn remove_folder(
    entry: &UndoEntry,
    path: &Path,
    remove: impl FnOnce(&Path) -> io::Result<()>,
) -> Step {
    let result = remove(path).map_err(|err| problem(path, &err));
    let mut step = single(entry, result, [path, path]);
    if step.done == 1 {
        step.removed.push(path.to_path_buf());
    }
    step
}

fn recreate_folder(
    entry: &UndoEntry,
    path: &Path,
    create: impl FnOnce(&Path) -> io::Result<()>,
) -> Step {
    let result = create(path).map_err(|err| problem(path, &err));
    let mut step = single(entry, result, [path, path]);
    if step.done == 1 {
        step.selected.push(path.to_path_buf());
    }
    step
}

/// Moves each item back; the ones that cannot go are reported, the others still go.
fn move_back(
    entry: &UndoEntry,
    pairs: &[(PathBuf, PathBuf)],
    restore: impl Fn(&Path, &Path) -> Result<(), String>,
) -> Step {
    let mut step = Step {
        total: pairs.len(),
        ..Step::default()
    };
    let mut moved = Vec::new();
    for (original, current) in pairs {
        step.touched
            .extend(parents([original.as_path(), current.as_path()]));
        match restore(current, original) {
            Ok(()) => moved.push((current.clone(), original.clone())),
            Err(message) => {
                step.first_problem.get_or_insert(message);
            }
        }
    }
    step.touched.sort();
    step.touched.dedup();
    step.done = moved.len();
    step.selected = moved.iter().map(|(_, to)| to.clone()).collect();
    step.undo = (!moved.is_empty() && matches!(entry, UndoEntry::Moved { .. }))
        .then_some(UndoEntry::Moved { pairs: moved });
    step
}

/// `from` goes to `to`, which must be free. Across devices it is copied and the verified source removed.
fn restore(from: &Path, to: &Path) -> Result<(), String> {
    match rename_no_replace(from, to) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::CrossesDevices => transfer_back(from, to),
        Err(err) => Err(problem(blamed(&err, from, to), &err)),
    }
}

/// A missing entry is the source's fault, any other refusal the target's.
fn blamed<'a>(err: &io::Error, from: &'a Path, to: &'a Path) -> &'a Path {
    if err.kind() == io::ErrorKind::NotFound {
        from
    } else {
        to
    }
}

fn transfer_back(from: &Path, to: &Path) -> Result<(), String> {
    if fs::symlink_metadata(to).is_ok() {
        return Err(problem(to, &io::ErrorKind::AlreadyExists.into()));
    }
    let request = Request {
        items: vec![Item {
            src: from.to_path_buf(),
            dst: to.to_path_buf(),
        }],
        op: Op::Move,
        policy: ConflictPolicy::Skip,
        overrides: Overrides::default(),
    };
    let summary = TransferHandle::new(|| {}).run(&request);
    if summary.items_done == 1 {
        return Ok(());
    }
    Err(summary.errors.iter().find(|e| !e.warning).map_or_else(
        || crate::tn("notice.transfer.errors", 1, &[]),
        ToString::to_string,
    ))
}
