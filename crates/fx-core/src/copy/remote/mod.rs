//! Copy and move between file systems when at least one side is remote.
//!
//! Every side goes through [`FileSystem`] (this machine is [`LocalFs`]), so the same walk serves upload,
//! download and server-to-server. Bytes stream through this machine unless both sides are one server whose
//! [`crate::Caps`] allow a server-side copy or move. A name is only ever created exclusively; a clash goes to
//! the same conflict flow as local copies. A move deletes a source only after its whole tree arrived without
//! errors or skips; anything else stays in place and is reported in [`Summary::kept_sources`].

mod endpoint;
mod file;
mod place;
mod route;
mod tree;
mod workers;

pub use endpoint::Endpoint;

use crate::EntryKind;
use crate::copy::conflict::ConflictPolicy;
use crate::copy::plan::Op;
use crate::copy::progress::{ErrorOp, Shared, is_cancelled};
use crate::copy::{CompletedItem, Completion, Item, Meta, Summary, Transfer};
use crate::fs::RemoveMode;
use crate::storage::{StorageKind, Strategy};
use endpoint::io_error;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

/// One top-level entry: `src` becomes exactly `dst`.
pub struct RemoteItem {
    pub src: Endpoint,
    pub dst: Endpoint,
}

pub struct RemoteRequest {
    pub items: Vec<RemoteItem>,
    pub op: Op,
    pub policy: ConflictPolicy,
    /// Files in flight at once, the per-server setting; lowered to what the file systems' stream limits allow.
    pub workers: usize,
}

impl RemoteRequest {
    /// Copies or moves each source into the folder `dest`, keeping its name.
    pub fn into_dir(
        sources: Vec<Endpoint>,
        dest: &Endpoint,
        op: Op,
        policy: ConflictPolicy,
        workers: usize,
    ) -> io::Result<Self> {
        let items = sources
            .into_iter()
            .map(|src| {
                let dst = dest.child(src.name())?;
                Ok(RemoteItem { src, dst })
            })
            .collect::<io::Result<_>>()?;
        Ok(Self {
            items,
            op,
            policy,
            workers,
        })
    }
}

impl Transfer {
    /// Starts a transfer in which a side may be remote; pause, resume, cancel and conflicts work as for [`Transfer::start`].
    pub fn start_remote(req: RemoteRequest, notify: impl Fn() + Send + Sync + 'static) -> Self {
        let items = req
            .items
            .iter()
            .map(|item| Item {
                src: item.src.shown(),
                dst: item.dst.shown(),
            })
            .collect();
        Self::spawn(req.op, items, notify, move |handle| {
            run(&req, handle.shared())
        })
    }
}

/// One file for a worker: copy `src` to exactly `dst`.
struct FileJob {
    item: usize,
    src: Endpoint,
    dst: Endpoint,
    meta: Meta,
    /// The listing gave a size, so it is already in the byte total.
    sized: bool,
}

/// Per top-level item: a move deletes its source only if both stay zero.
#[derive(Default)]
struct Tally {
    errors: AtomicU64,
    skipped: AtomicU64,
}

impl Tally {
    fn clean(&self) -> bool {
        self.errors.load(Ordering::Relaxed) == 0 && self.skipped.load(Ordering::Relaxed) == 0
    }
}

/// What the walk left to do for an item.
#[derive(Clone, Copy)]
enum Fate {
    /// Done already (onto itself) or failed.
    Settled,
    /// Moved by the server in one step: the item now lives exactly at its destination.
    Renamed,
    /// Copied by the workers; a move still has to remove the source.
    Streamed(EntryKind),
}

struct Ctx<'a> {
    sh: &'a Shared,
    op: Op,
    policy: ConflictPolicy,
    buf_size: usize,
    tallies: Vec<Tally>,
    /// Set when a server refuses `server_copy`, so the other files stream at once.
    server_copy_off: AtomicBool,
}

impl<'a> Ctx<'a> {
    fn new(req: &RemoteRequest, sh: &'a Shared) -> Self {
        Self {
            sh,
            op: req.op,
            policy: req.policy,
            buf_size: Strategy::for_kind(StorageKind::Remote, 1).buf_size,
            tallies: req.items.iter().map(|_| Tally::default()).collect(),
            server_copy_off: AtomicBool::new(false),
        }
    }

    fn fail(&self, item: usize, path: &Path, op: ErrorOp, e: &io::Error) {
        if is_cancelled(e) {
            return;
        }
        self.tallies[item].errors.fetch_add(1, Ordering::Relaxed);
        self.sh.record(path, op, e, false);
    }

    fn skip(&self, item: usize) {
        self.tallies[item].skipped.fetch_add(1, Ordering::Relaxed);
        crate::copy::progress::Progress::add(&self.sh.progress.skipped, 1);
    }
}

pub(crate) fn run(req: &RemoteRequest, sh: &Shared) -> Summary {
    let ctx = Ctx::new(req, sh);
    let workers = workers::worker_count(&req.items, req.workers);
    let fates = ctx.copy_all(&req.items, workers);
    let kept_sources = ctx.finish_moves(&req.items, &fates);
    ctx.summarize(req, kept_sources, &fates)
}

impl Ctx<'_> {
    /// A move removes each source whose copy is complete; the rest is kept and reported, never rolled back.
    fn finish_moves(&self, items: &[RemoteItem], fates: &[Fate]) -> Vec<PathBuf> {
        let mut kept = Vec::new();
        if self.op != Op::Move || self.sh.is_cancelled() {
            return kept;
        }
        for (i, (item, fate)) in items.iter().zip(fates).enumerate() {
            let Fate::Streamed(kind) = fate else { continue };
            if !self.tallies[i].clean() || !self.remove_source(i, item, *kind) {
                kept.push(item.src.shown());
            }
        }
        kept
    }

    fn remove_source(&self, i: usize, item: &RemoteItem, kind: EntryKind) -> bool {
        let mode = if kind == EntryKind::Dir {
            RemoveMode::Tree
        } else {
            RemoveMode::File
        };
        let removed = item.src.fs().remove(item.src.path(), mode);
        let Err(e) = removed else { return true };
        self.fail(i, &item.src.shown(), ErrorOp::Remove, &io_error(e));
        false
    }

    fn summarize(
        &self,
        req: &RemoteRequest,
        kept_sources: Vec<PathBuf>,
        fates: &[Fate],
    ) -> Summary {
        let cancelled = self.sh.is_cancelled();
        let snapshot = self.sh.snapshot();
        let items_done = self
            .tallies
            .iter()
            .filter(|tally| !cancelled && tally.clean())
            .count();
        Summary {
            op: req.op,
            items: req.items.len(),
            items_done,
            files: snapshot.files_done,
            bytes: snapshot.bytes_done,
            cloned: 0,
            skipped: snapshot.skipped,
            errors: self.sh.final_report(),
            cancelled,
            kept_sources,
            completed: renamed_items(&req.items, fates),
            plans: Vec::new(),
            elapsed: snapshot.elapsed,
        }
    }
}

/// Only moves the server did in one step are reported: their destination is known exactly and the way back is a rename.
fn renamed_items(items: &[RemoteItem], fates: &[Fate]) -> Vec<CompletedItem> {
    items
        .iter()
        .zip(fates)
        .filter(|(_, fate)| matches!(fate, Fate::Renamed))
        .map(|(item, _)| CompletedItem {
            src: item.src.shown(),
            dst: item.dst.shown(),
            how: Completion::Renamed,
            size: 0,
            mtime: None,
        })
        .collect()
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}
