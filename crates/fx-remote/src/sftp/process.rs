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

/// `ssh` never prompts. `accept_new` lets it remember unknown hosts; see [`needs_accept_new`].
/// `Destination::parse` already rejected anything `ssh` could take for an option.
pub(super) fn ssh_args(destination: &Destination, accept_new: bool) -> Vec<String> {
    let mut args: Vec<String> = ["-o", "BatchMode=yes"].map(str::to_owned).to_vec();
    if accept_new {
        args.extend([
            "-o".to_owned(),
            "StrictHostKeyChecking=accept-new".to_owned(),
        ]);
    }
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
pub(super) fn spawn(destination: &Destination, accept_new: bool) -> FsResult<SshProcess> {
    let mut command = ssh_command();
    command
        .args(ssh_args(destination, accept_new))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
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

/// BatchMode cannot answer the "unknown host" question, so under the default `ask` the connection
/// would just fail. Only then is the host remembered automatically; an explicit setting in the
/// user's ssh configuration (`yes`, `no`, `accept-new`, ...) always wins. A changed key is refused either way.
pub(super) fn needs_accept_new(config_dump: &str) -> bool {
    let value = config_dump
        .lines()
        .find_map(|line| line.strip_prefix("stricthostkeychecking "));
    value.is_none_or(|value| value.trim().eq_ignore_ascii_case("ask"))
}

/// Asks `ssh -G` for the effective configuration of `destination`. When that is unavailable
/// the default policy applies.
pub(super) async fn effective_accept_new(destination: &Destination) -> bool {
    let mut command = ssh_command();
    command.arg("-G");
    if let Some(port) = destination.port {
        command.args(["-p".to_owned(), port.to_string()]);
    }
    command.args(["--".to_owned(), destination.ssh_argument()]);
    command.stdin(Stdio::null()).stderr(Stdio::null());
    let Ok(output) = command.output().await else {
        return true;
    };
    needs_accept_new(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(windows)]
fn ssh_command() -> Command {
    let mut command = Command::new("ssh");
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

#[cfg(not(windows))]
fn ssh_command() -> Command {
    Command::new("ssh")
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

#[cfg(test)]
mod tests {
    use super::*;

    fn dest(port: Option<u16>) -> Destination {
        Destination {
            user: Some("me".to_owned()),
            host: "box".to_owned(),
            port,
        }
    }

    fn strings(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| (*part).to_owned()).collect()
    }

    #[test]
    fn arguments_without_port_or_host_key_policy() {
        assert_eq!(
            ssh_args(&dest(None), false),
            strings(&[
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=15",
                "-o",
                "ServerAliveInterval=15",
                "-s",
                "me@box",
                "sftp"
            ])
        );
    }

    #[test]
    fn arguments_with_port_and_accept_new() {
        assert_eq!(
            ssh_args(&dest(Some(2222)), true),
            strings(&[
                "-o",
                "BatchMode=yes",
                "-o",
                "StrictHostKeyChecking=accept-new",
                "-o",
                "ConnectTimeout=15",
                "-o",
                "ServerAliveInterval=15",
                "-p",
                "2222",
                "-s",
                "me@box",
                "sftp",
            ])
        );
    }

    #[test]
    fn ssh_never_prompts() {
        assert!(
            ssh_args(&dest(None), true)
                .windows(2)
                .any(|pair| pair == ["-o", "BatchMode=yes"])
        );
    }

    #[test]
    fn unset_or_ask_policy_needs_accept_new() {
        for dump in [
            "",
            "user me\nport 22\n",
            "stricthostkeychecking ask\n",
            "stricthostkeychecking ASK \n",
            "a b\nstricthostkeychecking ask\nz y",
        ] {
            assert!(needs_accept_new(dump), "{dump:?}");
        }
    }

    #[test]
    fn an_explicit_policy_is_left_alone() {
        for value in ["yes", "no", "accept-new", "off", "true"] {
            assert!(
                !needs_accept_new(&format!("hostname h\nstricthostkeychecking {value}\n")),
                "{value}"
            );
        }
    }

    #[test]
    fn a_missing_ssh_binary_is_explained() {
        let error = spawn_error(std::io::Error::from(std::io::ErrorKind::NotFound));
        assert!(
            matches!(&error, FsError::Connection(text) if text.contains("install OpenSSH")),
            "{error:?}"
        );
    }

    #[test]
    fn other_spawn_errors_stay_io_errors() {
        assert!(matches!(
            spawn_error(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
            FsError::PermissionDenied
        ));
    }
}
