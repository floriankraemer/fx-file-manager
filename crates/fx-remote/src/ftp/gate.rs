//! One shared connection, handed out to one user at a time.

use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use fx_core::FsResult;

struct State<T> {
    busy: bool,
    item: Option<T>,
}

/// Holds the single item (a control connection) that every operation needs exclusively.
/// A second user waits until the lease of the first is dropped.
pub(super) struct Gate<T> {
    state: Mutex<State<T>>,
    idle: Condvar,
}

impl<T> Gate<T> {
    pub(super) fn new(item: T) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                busy: false,
                item: Some(item),
            }),
            idle: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for the item. Opens a new one when a lost connection discarded the old one.
    pub(super) fn acquire(
        self: &Arc<Self>,
        open: impl FnOnce() -> FsResult<T>,
    ) -> FsResult<Lease<T>> {
        let mut state = self.lock();
        while state.busy {
            state = self
                .idle
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        state.busy = true;
        let item = state.item.take();
        drop(state);
        self.lease_of(item, open)
    }

    /// Like [`acquire`](Self::acquire), but `None` while somebody else holds the item.
    pub(super) fn try_acquire(
        self: &Arc<Self>,
        open: impl FnOnce() -> FsResult<T>,
    ) -> FsResult<Option<Lease<T>>> {
        let mut state = self.lock();
        if state.busy {
            return Ok(None);
        }
        state.busy = true;
        let item = state.item.take();
        drop(state);
        self.lease_of(item, open).map(Some)
    }

    fn lease_of(
        self: &Arc<Self>,
        item: Option<T>,
        open: impl FnOnce() -> FsResult<T>,
    ) -> FsResult<Lease<T>> {
        let item = match item {
            Some(item) => Ok(item),
            None => open(),
        };
        match item {
            Ok(item) => Ok(Lease {
                gate: Arc::clone(self),
                item: Some(item),
                healthy: true,
            }),
            Err(e) => {
                self.release(None);
                Err(e)
            }
        }
    }

    fn release(&self, item: Option<T>) {
        let mut state = self.lock();
        state.item = item;
        state.busy = false;
        drop(state);
        self.idle.notify_one();
    }
}

/// Exclusive use of the item. Dropping it hands the item back, unless it was marked broken.
pub(super) struct Lease<T> {
    gate: Arc<Gate<T>>,
    item: Option<T>,
    healthy: bool,
}

impl<T> Lease<T> {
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
