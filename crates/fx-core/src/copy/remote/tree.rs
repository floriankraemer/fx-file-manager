//! The walk: folders are created here in order, files go to the workers.

use super::endpoint::{Endpoint, io_error};
use super::place::meta_of;
use super::route::{Route, route};
use super::{Ctx, Fate, FileJob, RemoteItem, lock};
use crate::copy::plan::Op;
use crate::copy::progress::{ErrorOp, Progress};
use crate::fs::Stat;
use crate::{EntryKind, FsError, FsResult};
use std::io;
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

/// Walked files waiting for a worker, per worker.
const QUEUE_PER_WORKER: usize = 8;

type Queue = SyncSender<FileJob>;

impl Ctx<'_> {
    pub(super) fn copy_all(&self, items: &[RemoteItem], workers: usize) -> Vec<Fate> {
        let (tx, rx) = sync_channel(workers * QUEUE_PER_WORKER);
        let rx = Mutex::new(rx);
        thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| self.work(&rx));
            }
            let fates = items
                .iter()
                .enumerate()
                .map(|(i, item)| self.walk_item(i, item, &tx))
                .collect();
            self.sh
                .progress
                .walk_complete
                .store(true, Ordering::Release);
            drop(tx);
            fates
        })
    }

    fn work(&self, queue: &Mutex<Receiver<FileJob>>) {
        loop {
            // The guard must drop before the copy, or the workers take turns instead of running together.
            let next = lock(queue).recv();
            let Ok(job) = next else { return };
            self.copy_file(&job);
        }
    }

    fn walk_item(&self, i: usize, item: &RemoteItem, tx: &Queue) -> Fate {
        if self.sh.is_cancelled() {
            return Fate::Settled;
        }
        let (src, dst) = (&item.src, &item.dst);
        let stat = match preflight(self.op, item) {
            Ok(stat) => stat,
            Err(e) => {
                self.fail(i, &src.shown(), ErrorOp::Preflight, &e);
                return Fate::Settled;
            }
        };
        if self.op == Op::Move && (src.is_same_entry(dst) || self.moved_in_place(i, item)) {
            return Fate::Settled;
        }
        self.walk_entry(i, (src, dst), &stat, tx);
        Fate::Streamed(stat.kind)
    }

    /// One server-side move for the whole item. False when the item has to be copied and deleted instead.
    fn moved_in_place(&self, i: usize, item: &RemoteItem) -> bool {
        let (src, dst) = (&item.src, &item.dst);
        let by_server = route(Op::Move, src.on_same_server(dst), src.fs().caps());
        if by_server != Route::ServerSide {
            return false;
        }
        match move_on_server(src, dst) {
            Ok(()) => {
                Progress::add(&self.sh.progress.files_total, 1);
                Progress::add(&self.sh.progress.files_done, 1);
                true
            }
            Err(FsError::AlreadyExists | FsError::Unsupported) => false,
            Err(e) => {
                self.fail(i, &src.shown(), ErrorOp::Rename, &io_error(e));
                true
            }
        }
    }

    fn walk_entry(&self, i: usize, (src, dst): (&Endpoint, &Endpoint), stat: &Stat, tx: &Queue) {
        match stat.kind {
            EntryKind::Dir => self.copy_dir(i, (src, dst), tx),
            EntryKind::File => self.enqueue(i, (src, dst), stat, tx),
            EntryKind::Symlink | EntryKind::Other => self.unsupported(i, src),
        }
    }

    fn copy_dir(&self, i: usize, (src, dst): (&Endpoint, &Endpoint), tx: &Queue) {
        let made = self.make_dir(src, dst);
        let dst = match made {
            Ok(Some(dst)) => dst,
            Ok(None) => return self.skip(i),
            Err(e) => return self.fail(i, &dst.shown(), ErrorOp::CreateDir, &e),
        };
        let listing = match src.fs().list(src.path()) {
            Ok(listing) => listing,
            Err(e) => return self.fail(i, &src.shown(), ErrorOp::List, &io_error(e)),
        };
        for entry in &listing.entries {
            if self.sh.is_cancelled() {
                return;
            }
            let name = listing.name(entry);
            let stat = Stat {
                kind: entry.kind,
                size: entry.size,
                modified: entry.modified,
                created: entry.created,
                mode: None,
            };
            match (src.child(name), dst.child(name)) {
                (Ok(child_src), Ok(child_dst)) => {
                    self.walk_entry(i, (&child_src, &child_dst), &stat, tx);
                }
                (Err(e), _) | (_, Err(e)) => self.fail(i, &src.shown(), ErrorOp::List, &e),
            }
        }
    }

    fn enqueue(&self, i: usize, (src, dst): (&Endpoint, &Endpoint), stat: &Stat, tx: &Queue) {
        let meta = meta_of(stat.kind, stat.size, stat.modified);
        Progress::add(&self.sh.progress.files_total, 1);
        Progress::add(&self.sh.progress.bytes_total, meta.size);
        let job = FileJob {
            item: i,
            src: src.clone(),
            dst: dst.clone(),
            meta,
            sized: stat.size.is_some(),
        };
        // A send fails only when every worker is gone, and then nothing is left to do.
        let _ = tx.send(job);
    }

    /// Links, sockets and devices have no meaning on the other side; the report says so without failing the item,
    /// but a skipped entry keeps a move from deleting a source that was never copied completely.
    fn unsupported(&self, i: usize, src: &Endpoint) {
        let e = io::Error::new(
            io::ErrorKind::Unsupported,
            "only files and folders are copied",
        );
        self.sh.record(&src.shown(), ErrorOp::Unsupported, &e, true);
        self.skip(i);
    }
}

fn preflight(op: Op, item: &RemoteItem) -> io::Result<Stat> {
    let stat = item.src.fs().stat(item.src.path()).map_err(io_error)?;
    let into_itself = stat.kind == EntryKind::Dir && item.dst.is_inside(&item.src);
    if into_itself && !(op == Op::Move && item.src.is_same_entry(&item.dst)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a folder cannot be copied into itself",
        ));
    }
    Ok(stat)
}

/// Rename never replaces; a server-side move that might replace only runs after the target is seen to be free.
fn move_on_server(src: &Endpoint, dst: &Endpoint) -> FsResult<()> {
    let fs = src.fs();
    if fs.caps().rename {
        return fs.rename(src.path(), dst.path());
    }
    match fs.stat(dst.path()) {
        Ok(_) => Err(FsError::AlreadyExists),
        Err(FsError::NotFound) => fs.server_move(src.path(), dst.path()),
        Err(e) => Err(e),
    }
}
