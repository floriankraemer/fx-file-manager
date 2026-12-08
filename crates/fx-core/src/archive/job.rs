//! Runs an archive operation as a [`Transfer`], so watchers treat it like a copy.

use crate::copy::{Item, Op, Shared, Summary, Transfer, TransferHandle};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// `run` returns whether the whole job went through; errors are recorded in the shared state.
pub(super) fn spawn(
    items: Vec<Item>,
    notify: impl Fn() + Send + Sync + 'static,
    run: impl FnOnce(&Arc<Shared>) -> bool + Send + 'static,
) -> Transfer {
    let count = items.len();
    Transfer::spawn(Op::Copy, items, notify, move |handle| {
        let complete = run(handle.shared());
        summary(handle, count, complete)
    })
}

fn summary(handle: &TransferHandle, items: usize, complete: bool) -> Summary {
    let shared = handle.shared();
    let p = &shared.progress;
    let load = |c: &std::sync::atomic::AtomicU64| c.load(Ordering::Relaxed);
    let clean = complete && load(&p.errors) == 0 && load(&p.skipped) == 0;
    Summary {
        op: Op::Copy,
        items,
        // ponytail: all or nothing; count per selected entry if a watcher ever needs it.
        items_done: if clean { items } else { 0 },
        files: load(&p.files_done),
        bytes: load(&p.bytes_done),
        cloned: 0,
        skipped: load(&p.skipped),
        errors: shared.final_report(),
        cancelled: shared.is_cancelled(),
        kept_sources: Vec::new(),
        completed: Vec::new(),
        plans: Vec::new(),
        elapsed: handle.snapshot().elapsed,
    }
}
