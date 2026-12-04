//! The signature every provider implements.

use crate::profile::ServerProfile;
use crate::runtime::RemoteRuntime;
use crate::secrets::Secrets;
use fx_core::{FileSystem, FsError, FsResult};
use std::sync::Arc;

/// Opens a connection. Blocking: the caller runs it on a worker thread and applies its own timeout.
/// Providers drive their async code through the given runtime and must not panic on bad credentials.
pub type Connector =
    fn(&ServerProfile, &Secrets, &'static RemoteRuntime) -> FsResult<Arc<dyn FileSystem>>;

/// Stands in for a provider whose cargo feature is off, and for one not written yet.
pub(crate) fn unavailable(
    _: &ServerProfile,
    _: &Secrets,
    _: &'static RemoteRuntime,
) -> FsResult<Arc<dyn FileSystem>> {
    Err(FsError::Unsupported)
}
