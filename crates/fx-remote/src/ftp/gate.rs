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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread;

    const SHORT: Duration = Duration::from_millis(60);

    fn opener(next: &AtomicU32) -> impl FnOnce() -> FsResult<u32> + '_ {
        || Ok(next.fetch_add(1, Ordering::SeqCst))
    }

    #[test]
    fn a_reader_and_a_writer_can_run_side_by_side() {
        let opened = AtomicU32::new(10);
        let gate = Gate::new(1);
        let reader = gate.acquire(opener(&opened)).unwrap();
        let writer = gate.acquire(opener(&opened)).unwrap();
        assert_eq!((*reader, *writer), (1, 10));
        assert_eq!(
            opened.load(Ordering::SeqCst),
            11,
            "only the second connection was dialed"
        );
    }

    #[test]
    fn a_third_acquire_times_out_with_a_bounded_wait() {
        let gate = Gate::new(1);
        let _a = gate.acquire(|| Ok(2)).unwrap();
        let _b = gate.acquire(|| Ok(2)).unwrap();
        let started = Instant::now();
        let error = gate
            .acquire_within(SHORT, || Ok(3))
            .err()
            .expect("no free connection");
        assert!(
            matches!(&error, FsError::Io(e) if e.kind() == io::ErrorKind::TimedOut),
            "{error:?}"
        );
        assert!(started.elapsed() >= SHORT);
    }

    #[test]
    fn a_released_lease_serves_a_waiting_acquire() {
        let gate = Gate::new(1);
        let a = gate.acquire(|| Ok(2)).unwrap();
        let _b = gate.acquire(|| Ok(2)).unwrap();
        let waiter = thread::spawn({
            let gate = Arc::clone(&gate);
            move || {
                gate.acquire_within(Duration::from_secs(10), || Ok(9))
                    .map(|lease| *lease)
            }
        });
        thread::sleep(SHORT);
        drop(a);
        assert_eq!(waiter.join().unwrap().unwrap(), 1);
    }

    #[test]
    fn the_unbounded_acquire_also_wakes_on_release() {
        let gate = Gate::new(1);
        let a = gate.acquire(|| Ok(2)).unwrap();
        let _b = gate.acquire(|| Ok(2)).unwrap();
        let waiter = thread::spawn({
            let gate = Arc::clone(&gate);
            move || gate.acquire(|| Ok(9)).map(|lease| *lease)
        });
        thread::sleep(SHORT);
        drop(a);
        assert_eq!(waiter.join().unwrap().unwrap(), 1);
    }

    #[test]
    fn a_healthy_lease_returns_its_connection_for_reuse() {
        let opened = AtomicU32::new(10);
        let gate = Gate::new(1);
        drop(gate.acquire(opener(&opened)).unwrap());
        assert_eq!(*gate.acquire(opener(&opened)).unwrap(), 1);
        assert_eq!(opened.load(Ordering::SeqCst), 10);
    }

    #[test]
    fn a_discarded_lease_makes_the_next_user_dial_again() {
        let opened = AtomicU32::new(10);
        let gate = Gate::new(1);
        let mut lease = gate.acquire(opener(&opened)).unwrap();
        assert!(lease.is_healthy());
        lease.discard();
        assert!(!lease.is_healthy());
        drop(lease);
        assert_eq!(*gate.acquire(opener(&opened)).unwrap(), 10);
    }

    #[test]
    fn tracking_discards_only_after_a_lost_connection() {
        let gate = Gate::new(1);
        let mut lease = gate.acquire(|| Ok(2)).unwrap();
        assert!(lease.track::<()>(Err(FsError::NotFound)).is_err());
        assert!(lease.is_healthy());
        assert_eq!(lease.track(Ok(5)).unwrap(), 5);
        assert!(lease.is_healthy());
        assert!(
            lease
                .track::<()>(Err(FsError::Connection("gone".into())))
                .is_err()
        );
        assert!(!lease.is_healthy());
    }

    #[test]
    fn a_failed_dial_frees_its_slot() {
        let gate = Gate::new(1);
        let _held = gate.acquire(|| Ok(2)).unwrap();
        for _ in 0..3 {
            assert!(
                gate.acquire_within(SHORT, || Err(FsError::Connection("down".into())))
                    .is_err()
            );
        }
        assert!(
            gate.acquire_within(SHORT, || Ok(7)).is_ok(),
            "failed dials must not leak leases"
        );
    }

    #[test]
    fn take_idle_leases_every_idle_connection_once() {
        let gate = Gate::new(1);
        assert!(!gate.in_use());
        let idle = gate.take_idle();
        assert_eq!(idle.len(), 1);
        assert!(gate.in_use());
        assert!(gate.take_idle().is_empty());
        drop(idle);
        assert!(!gate.in_use());
        assert_eq!(gate.take_idle().len(), 1);
    }

    #[test]
    fn in_use_follows_the_leases() {
        let gate = Gate::new(1);
        let lease = gate.acquire(|| Ok(2)).unwrap();
        assert!(gate.in_use());
        drop(lease);
        assert!(!gate.in_use());
    }

    #[test]
    fn a_lease_gives_mutable_access_to_its_item() {
        let gate = Gate::new(1);
        let mut lease = gate.acquire(|| Ok(2)).unwrap();
        *lease += 5;
        drop(lease);
        assert_eq!(*gate.acquire(|| Ok(0)).unwrap(), 6);
    }

    #[test]
    fn the_pool_has_room_for_one_reader_and_one_writer() {
        assert_eq!(SESSIONS, 2);
    }
}
