//! The system `ssh` client run as the SFTP transport, the same way on every OS.

use super::target::Destination;
use fx_core::{FsError, FsResult};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};

const CONNECT_TIMEOUT_SECS: u32 = 15;
const KEEP_ALIVE_SECS: u32 = 15;
const STDERR_GRACE: Duration = Duration::from_secs(2);
const STDERR_LIMIT: u64 = 16 * 1024;

pub(super) struct SshProcess {
    pub child: Child,
    pub stdin: ChildStdin,
    pub stdout: ChildStdout,
    pub stderr: ChildStderr,
}

/// Unknown hosts are remembered, a changed key is refused, and `ssh` never prompts.
/// `Destination::parse` already rejected anything `ssh` could take for an option.
pub(super) fn ssh_args(destination: &Destination) -> Vec<String> {
    let mut args: Vec<String> = [
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=accept-new",
    ]
    .map(str::to_owned)
    .to_vec();
    args.extend([
        "-o".to_owned(),
        format!("ConnectTimeout={CONNECT_TIMEOUT_SECS}"),
    ]);
    args.extend([
        "-o".to_owned(),
        format!("ServerAliveInterval={KEEP_ALIVE_SECS}"),
    ]);
    if let Some(port) = destination.port {
        args.extend(["-p".to_owned(), port.to_string()]);
    }
    args.extend([
        "-s".to_owned(),
        destination.ssh_argument(),
        "sftp".to_owned(),
    ]);
    args
}

/// Must run inside the Tokio runtime. The child is killed when `SshProcess::child` is dropped.
pub(super) fn spawn(destination: &Destination) -> FsResult<SshProcess> {
    let mut command = Command::new("ssh");
    command
        .args(ssh_args(destination))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let mut child = command.spawn().map_err(spawn_error)?;
    let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let (Some(stdin), Some(stdout), Some(stderr)) = pipes else {
        return Err(FsError::Connection("ssh pipes unavailable".to_owned()));
    };
    Ok(SshProcess {
        child,
        stdin,
        stdout,
        stderr,
    })
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn spawn_error(error: std::io::Error) -> FsError {
    if error.kind() == std::io::ErrorKind::NotFound {
        return FsError::Connection("the ssh client was not found; install OpenSSH".to_owned());
    }
    error.into()
}

/// What `ssh` printed before it ended, which is the only place it says why a connection failed.
pub(super) async fn drain_stderr(stderr: ChildStderr) -> String {
    let mut text = String::new();
    let mut limited = stderr.take(STDERR_LIMIT);
    let read = limited.read_to_string(&mut text);
    let _ = tokio::time::timeout(STDERR_GRACE, read).await;
    text
}
