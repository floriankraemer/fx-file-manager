//! Opens the `ssh` master connection and the SFTP session on top of it.

use super::blocking::block_on_timeout;
use super::error::{map_sftp, map_ssh};
use super::fs::SftpFs;
use super::target::Destination;
use crate::profile::{ServerConfig, ServerProfile};
use crate::runtime::RemoteRuntime;
use crate::secrets::Secrets;
use fx_core::{FileSystem, FsError, FsResult};
use openssh::{KnownHosts, SessionBuilder};
use openssh_sftp_client::{Sftp, SftpOptions};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const SSH_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const SSH_KEEP_ALIVE: Duration = Duration::from_secs(15);
/// Covers key exchange, ProxyJump hops and starting the remote `sftp-server`.
const CONNECT_LIMIT: Duration = Duration::from_secs(60);

/// No secrets are used: authentication is up to `ssh` (keys, agent, config). Prompts are disabled.
pub(crate) fn connect(
    profile: &ServerProfile,
    _: &Secrets,
    runtime: &'static RemoteRuntime,
) -> FsResult<Arc<dyn FileSystem>> {
    let ServerConfig::Ssh {
        host_or_alias,
        port,
    } = &profile.config
    else {
        return Err(FsError::Unsupported);
    };
    let destination = Destination::parse(host_or_alias, *port)
        .ok_or_else(|| FsError::Protocol(format!("not a valid SSH host: {host_or_alias}")))?;
    let (sftp, home) = block_on_timeout(runtime, CONNECT_LIMIT, establish(&destination))?;
    Ok(Arc::new(SftpFs::new(runtime, sftp, home)))
}

async fn establish(destination: &Destination) -> FsResult<(Sftp, PathBuf)> {
    let session = session_builder(destination)
        .connect_mux(&destination.host)
        .await
        .map_err(|error| map_ssh(&error))?;
    let sftp = Sftp::from_session(session, SftpOptions::new())
        .await
        .map_err(map_sftp)?;
    let home = sftp.fs().canonicalize(".").await.map_err(map_sftp)?;
    Ok((sftp, home))
}

/// Unknown hosts are remembered, a changed key is refused.
fn session_builder(destination: &Destination) -> SessionBuilder {
    let mut builder = SessionBuilder::default();
    builder
        .known_hosts_check(KnownHosts::Add)
        .connect_timeout(SSH_CONNECT_TIMEOUT)
        .server_alive_interval(SSH_KEEP_ALIVE);
    if let Some(user) = &destination.user {
        builder.user(user.clone());
    }
    if let Some(port) = destination.port {
        builder.port(port);
    }
    builder
}
