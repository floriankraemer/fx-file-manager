//! Registry from a provider kind to the code that opens a connection of that kind.

#[cfg(feature = "ftp")]
use crate::ftp::connect as connect_ftp;
#[cfg(feature = "gdrive")]
use crate::gdrive::connect as connect_gdrive;
use crate::profile::ServerProfile;
use crate::runtime;
use crate::runtime::RemoteRuntime;
#[cfg(feature = "s3")]
use crate::s3::connect as connect_s3;
use crate::secrets::Secrets;
#[cfg(feature = "sftp")]
use crate::sftp::connect as connect_sftp;
#[cfg(feature = "webdav")]
use crate::webdav::connect as connect_webdav;
use fx_core::{FileSystem, FsError, FsResult, ProviderKind, RemotePath};
use std::sync::Arc;
use std::time::{Duration, Instant};
#[cfg(not(feature = "sftp"))]
use unavailable as connect_sftp;
#[cfg(not(feature = "ftp"))]
use unavailable as connect_ftp;
#[cfg(not(feature = "webdav"))]
use unavailable as connect_webdav;
#[cfg(not(feature = "s3"))]
use unavailable as connect_s3;
#[cfg(not(feature = "gdrive"))]
use unavailable as connect_gdrive;

/// Opens a connection. Blocking: the caller runs it on a worker thread and applies its own timeout.
/// Providers drive their async code through the given runtime and must not panic on bad credentials.
pub type Connector =
    fn(&ServerProfile, &Secrets, &'static RemoteRuntime) -> FsResult<Arc<dyn FileSystem>>;

pub(crate) fn unavailable(
    _: &ServerProfile,
    _: &Secrets,
    _: &'static RemoteRuntime,
) -> FsResult<Arc<dyn FileSystem>> {
    Err(FsError::Unsupported)
}

/// The connector of `kind`, which fails with [`FsError::Unsupported`] when its cargo feature is off.
pub fn connector(kind: ProviderKind) -> Connector {
    match kind {
        ProviderKind::Sftp => connect_sftp,
        ProviderKind::Ftp => connect_ftp,
        ProviderKind::WebDav => connect_webdav,
        ProviderKind::S3 => connect_s3,
        ProviderKind::GoogleDrive => connect_gdrive,
    }
}

pub fn connect(profile: &ServerProfile, secrets: &Secrets) -> FsResult<Arc<dyn FileSystem>> {
    connector(profile.kind())(profile, secrets, runtime())
}

/// What a successful test tells the form.
#[derive(Clone, Debug)]
pub struct ConnectReport {
    pub elapsed: Duration,
}

/// Connects, lists the starting folder and drops the connection.
pub fn test_connection(profile: &ServerProfile, secrets: &Secrets) -> FsResult<ConnectReport> {
    let started = Instant::now();
    let fs = connect(profile, secrets)?;
    fs.list(&profile_start(profile))?;
    Ok(ConnectReport {
        elapsed: started.elapsed(),
    })
}

fn profile_start(profile: &ServerProfile) -> RemotePath {
    profile.starting_folder.clone()
}
