//! Registry from a provider kind to the code that opens a connection of that kind.

use crate::connector::Connector;
#[cfg(not(feature = "sftp"))]
use crate::connector::unavailable as connect_sftp;
#[cfg(not(feature = "ftp"))]
use crate::connector::unavailable as connect_ftp;
#[cfg(not(feature = "webdav"))]
use crate::connector::unavailable as connect_webdav;
#[cfg(not(feature = "s3"))]
use crate::connector::unavailable as connect_s3;
#[cfg(not(feature = "gdrive"))]
use crate::connector::unavailable as connect_gdrive;
#[cfg(feature = "ftp")]
use crate::ftp::connect as connect_ftp;
#[cfg(feature = "gdrive")]
use crate::gdrive::connect as connect_gdrive;
use crate::profile::ServerProfile;
use crate::runtime;
#[cfg(feature = "s3")]
use crate::s3::connect as connect_s3;
use crate::secrets::Secrets;
#[cfg(feature = "sftp")]
use crate::sftp::connect as connect_sftp;
#[cfg(feature = "webdav")]
use crate::webdav::connect as connect_webdav;
use fx_core::{FileSystem, FsResult, ProviderKind, RemotePath};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The connector of `kind`, which fails with [`FsError::Unsupported`] when its cargo feature is off.
pub fn connector(kind: ProviderKind) -> Connector {
    match kind {
        ProviderKind::Sftp => connect_sftp,
        ProviderKind::Ftp => connect_ftp,
        ProviderKind::WebDav => connect_webdav,
        ProviderKind::S3 => connect_s3,
        ProviderKind::GoogleDrive => connect_gdrive,
        ProviderKind::Portable => crate::connector::unavailable,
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
