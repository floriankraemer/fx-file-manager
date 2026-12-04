//! Starts `ssh -s <host> sftp` and runs the SFTP session over its stdio.

use super::error::{classify_ssh_text, map_sftp};
use super::fs::SftpFs;
use super::process::{SshProcess, drain_stderr, effective_accept_new, spawn};
use super::target::Destination;
use crate::profile::{ServerConfig, ServerProfile};
use crate::runtime::RemoteRuntime;
use crate::secrets::Secrets;
use fx_core::{FileSystem, FsError, FsResult};
use openssh_sftp_client::{Sftp, SftpAuxiliaryData, SftpOptions};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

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
    let (sftp, home) = runtime.block_on_timeout(CONNECT_LIMIT, establish(&destination))?;
    Ok(Arc::new(SftpFs::new(runtime, sftp, home)))
}

async fn establish(destination: &Destination) -> FsResult<(Sftp, PathBuf)> {
    let SshProcess {
        child,
        stdin,
        stdout,
        stderr,
    } = spawn(destination, effective_accept_new(destination).await)?;
    // The session owns the child: dropping the last handle to the session kills `ssh`.
    let keep_child = SftpAuxiliaryData::Boxed(Box::new(Mutex::new(child)));
    let session = Sftp::new_with_auxiliary(stdin, stdout, SftpOptions::new(), keep_child).await;
    let sftp = match session {
        Ok(sftp) => sftp,
        Err(error) => return Err(explain_failure(error, stderr).await),
    };
    let home = sftp.fs().canonicalize(".").await.map_err(map_sftp)?;
    Ok((sftp, home))
}

async fn explain_failure(
    error: openssh_sftp_client::Error,
    stderr: tokio::process::ChildStderr,
) -> FsError {
    let said = drain_stderr(stderr).await;
    if said.trim().is_empty() {
        return map_sftp(error);
    }
    classify_ssh_text(&said)
}
