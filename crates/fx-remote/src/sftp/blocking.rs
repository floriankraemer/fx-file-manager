//! The blocking facade: callers are plain threads, but a provider may also be called from a runtime worker.

use crate::runtime::RemoteRuntime;
use fx_core::{FsError, FsResult};
use std::future::Future;
use std::time::Duration;
use tokio::runtime::Handle;

/// Runs `future` to completion on `runtime`. Called on one of its workers, the worker hands its queue to
/// another thread first, so the call cannot starve the tasks it is waiting for.
pub(super) fn block_on<T>(runtime: &RemoteRuntime, future: impl Future<Output = T>) -> T {
    let handle = runtime.handle();
    if Handle::try_current().is_ok() {
        return tokio::task::block_in_place(|| handle.block_on(future));
    }
    handle.block_on(future)
}

pub(super) fn block_on_timeout<T>(
    runtime: &RemoteRuntime,
    limit: Duration,
    future: impl Future<Output = FsResult<T>>,
) -> FsResult<T> {
    block_on(runtime, tokio::time::timeout(limit, future))
        .unwrap_or_else(|_| Err(FsError::Connection("timed out".to_owned())))
}
