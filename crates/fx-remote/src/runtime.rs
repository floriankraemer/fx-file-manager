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
        let guarded = async { tokio::time::timeout(limit, future).await };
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn within<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(work()).ok());
        rx.recv_timeout(Duration::from_secs(10))
            .expect("the call finished instead of deadlocking")
    }

    #[test]
    fn block_on_runs_a_future_from_a_plain_thread() {
        assert_eq!(within(|| runtime().block_on(async { 7 })), 7);
    }

    async fn slow_nested() -> i32 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        42
    }

    #[test]
    fn block_on_from_a_runtime_worker_does_not_deadlock() {
        let value = within(|| {
            let rt = runtime();
            let task = rt
                .handle()
                .spawn(async { runtime().block_on(slow_nested()) });
            rt.block_on(task).unwrap()
        });
        assert_eq!(value, 42);
    }

    async fn echo(n: i32) -> i32 {
        n
    }

    fn nested(n: i32) -> i32 {
        runtime().block_on(echo(n))
    }

    #[test]
    fn nested_calls_on_every_worker_at_once_still_finish() {
        let total = within(|| {
            let rt = runtime();
            let tasks: Vec<_> = (0..8)
                .map(|n| rt.handle().spawn(async move { nested(n) }))
                .collect();
            tasks
                .into_iter()
                .map(|task| rt.block_on(task).unwrap())
                .sum::<i32>()
        });
        assert_eq!(total, 28);
    }

    #[test]
    fn timeout_turns_a_stalled_future_into_a_lost_connection() {
        let error = within(|| {
            runtime()
                .block_on_timeout(
                    Duration::from_millis(30),
                    std::future::pending::<FsResult<()>>(),
                )
                .unwrap_err()
        });
        assert!(
            matches!(&error, FsError::Connection(text) if text == "timed out"),
            "{error:?}"
        );
        assert!(error.is_connection_lost());
    }

    #[test]
    fn timeout_passes_the_result_of_a_fast_future_through() {
        assert_eq!(
            within(|| runtime()
                .block_on_timeout(Duration::from_secs(5), async { Ok(5) })
                .unwrap()),
            5
        );
        let error = within(|| {
            runtime()
                .block_on_timeout(Duration::from_secs(5), async {
                    Err::<(), _>(FsError::NotFound)
                })
                .unwrap_err()
        });
        assert!(matches!(error, FsError::NotFound));
    }

    #[test]
    fn the_runtime_is_a_process_wide_singleton() {
        assert!(std::ptr::eq(runtime(), runtime()));
    }
}
