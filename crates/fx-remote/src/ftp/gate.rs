//! A small pool of control connections, each handed out to one user at a time.

use std::io;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use fx_core::{FsError, FsResult};

/// One reader and one writer must be able to run side by side (a copy within one server streams
/// from a download into an upload), so a single connection is not enough; more would only
/// trip servers' per-user connection limits.
pub(super) const SESSIONS: usize = 2;

struct State<T> {
    leased: usize,
    idle: Vec<T>,
}

impl<T> State<T> {
    fn exhausted(&self) -> bool {
        self.idle.is_empty() && self.leased >= SESSIONS
    }
}

/// Holds up to [`SESSIONS`] items (control connections); a further user waits until a lease is dropped.
///
/// A [`Lease`] is exclusive and lives as long as its holder: a streaming reader or writer keeps
/// one for the whole transfer. A holder that needs a second lease while holding one therefore
/// must not wait without a bound, or two such holders deadlock; use [`acquire_within`](Self::acquire_within).
///
/// The pool never queues the transfer engine: [`fx_core::Caps::max_streams`] makes it run no more streams than
/// there are items, so waiting only happens for streams opened outside the engine or by concurrent transfers.
pub(super) struct Gate<T> {
    state: Mutex<State<T>>,
    released: Condvar,
}

impl<T> Gate<T> {
    pub(super) fn new(item: T) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                leased: 0,
                idle: vec![item],
            }),
            released: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for an item. Opens a new one while fewer than [`SESSIONS`] exist.
    pub(super) fn acquire(
        self: &Arc<Self>,
        open: impl FnOnce() -> FsResult<T>,
    ) -> FsResult<Lease<T>> {
        let mut state = self.lock();
        while state.exhausted() {
            state = self
                .released
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        self.lease_from(state, open)
    }

    /// Like [`acquire`](Self::acquire), but fails with a timeout error after `limit`.
    pub(super) fn acquire_within(
        self: &Arc<Self>,
        limit: Duration,
        open: impl FnOnce() -> FsResult<T>,
    ) -> FsResult<Lease<T>> {
        let deadline = Instant::now() + limit;
        let mut state = self.lock();
        while state.exhausted() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(FsError::Io(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "every connection to the server is busy with another transfer",
                )));
            }
            state = self
                .released
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        self.lease_from(state, open)
    }

    /// Leases every idle item, so each can be kept alive. Empty while all of them are in use or lost.
    pub(super) fn take_idle(self: &Arc<Self>) -> Vec<Lease<T>> {
        let mut state = self.lock();
        let items = std::mem::take(&mut state.idle);
        state.leased += items.len();
        drop(state);
        items.into_iter().map(|item| self.lease_of(item)).collect()
    }

    /// True while any item is leased out.
    pub(super) fn in_use(&self) -> bool {
        self.lock().leased > 0
    }

    fn lease_from(
        self: &Arc<Self>,
        mut state: MutexGuard<'_, State<T>>,
        open: impl FnOnce() -> FsResult<T>,
    ) -> FsResult<Lease<T>> {
        state.leased += 1;
        let item = state.idle.pop();
        drop(state);
        let item = match item {
            Some(item) => Ok(item),
            None => open(),
        };
        match item {
            Ok(item) => Ok(self.lease_of(item)),
            Err(e) => {
                self.release(None);
                Err(e)
            }
        }
    }

    fn lease_of(self: &Arc<Self>, item: T) -> Lease<T> {
        Lease {
            gate: Arc::clone(self),
            item: Some(item),
            healthy: true,
        }
    }

    fn release(&self, item: Option<T>) {
        let mut state = self.lock();
        state.leased -= 1;
        state.idle.extend(item);
        drop(state);
        self.released.notify_one();
    }
}

/// Exclusive use of one item. Dropping it hands the item back, unless it was marked broken.
pub(super) struct Lease<T> {
    gate: Arc<Gate<T>>,
    item: Option<T>,
    healthy: bool,
}

impl<T> Lease<T> {
    pub(super) fn is_healthy(&self) -> bool {
        self.healthy
    }

    /// The next user opens a fresh connection instead of reusing this one.
    pub(super) fn discard(&mut self) {
        self.healthy = false;
    }

    /// Passes `result` through and discards the connection when it reports it is lost.
    pub(super) fn track<R>(&mut self, result: FsResult<R>) -> FsResult<R> {
        if matches!(&result, Err(e) if e.is_connection_lost()) {
            self.discard();
        }
        result
    }
}

impl<T> Deref for Lease<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.item
            .as_ref()
            .expect("a lease holds its item until dropped")
    }
}

impl<T> DerefMut for Lease<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.item
            .as_mut()
            .expect("a lease holds its item until dropped")
    }
}

impl<T> Drop for Lease<T> {
    fn drop(&mut self) {
        let item = self.item.take().filter(|_| self.healthy);
        self.gate.release(item);
    }
}
