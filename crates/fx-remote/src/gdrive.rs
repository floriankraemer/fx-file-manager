//! gdrive provider. Skeleton: a later change implements [`connect`].

use crate::connector::unavailable;
use crate::profile::ServerProfile;
use crate::runtime::RemoteRuntime;
use crate::secrets::Secrets;
use fx_core::{FileSystem, FsResult};
use std::sync::Arc;

pub(crate) fn connect(
    profile: &ServerProfile,
    secrets: &Secrets,
    runtime: &'static RemoteRuntime,
) -> FsResult<Arc<dyn FileSystem>> {
    unavailable(profile, secrets, runtime)
}
