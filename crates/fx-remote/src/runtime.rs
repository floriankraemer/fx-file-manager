//! The one Tokio runtime of the process, with a blocking facade.

use fx_core::{FsError, FsResult};
use std::future::Future;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::runtime::{Builder, Handle, Runtime};

const WORKER_THREADS: usize = 2;

pub struct RemoteRuntime {
    runtime: Runtime,
}

impl RemoteRuntime {
    fn start() -> Self {
        let runtime = Builder::new_multi_thread()
            .worker_threads(WORKER_THREADS)
            .thread_name("fx-remote")
            .enable_all()
            .build()
            .expect("the Tokio runtime starts: it needs only threads and an event poller");
        Self { runtime }
    }

    /// Runs `future` to completion and blocks the calling thread. Called on a Tokio worker, the worker
    /// hands its queue to another thread first, so the call cannot starve the tasks it waits for.
    pub fn block_on<F: Future>(&self, future: F) -> F::Output {
        if Handle::try_current().is_ok() {
            return tokio::task::block_in_place(|| self.runtime.handle().block_on(future));
        }
        self.runtime.block_on(future)
    }

    /// Like [`block_on`](Self::block_on), failing with a lost-connection error after `limit`.
    pub fn block_on_timeout<T>(
        &self,
        limit: Duration,
        future: impl Future<Output = FsResult<T>>,
    ) -> FsResult<T> {
        let guarded = tokio::time::timeout(limit, future);
        self.block_on(guarded)
            .unwrap_or_else(|_| Err(FsError::Connection("timed out".to_owned())))
    }

    /// For providers that keep tasks (keep-alive, reader pumps) running between calls.
    pub fn handle(&self) -> Handle {
        self.runtime.handle().clone()
    }
}

/// Starts the runtime on first use.
pub fn runtime() -> &'static RemoteRuntime {
    static RUNTIME: OnceLock<RemoteRuntime> = OnceLock::new();
    RUNTIME.get_or_init(RemoteRuntime::start)
}
