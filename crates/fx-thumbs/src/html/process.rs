//! Runs a child process that can be given up on.

use crate::ThumbError;
use std::io::{self, ErrorKind};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(25);

/// Runs `command` silently to a successful end. On timeout or cancellation it is killed; it is always reaped.
pub(super) fn run(
    command: &mut Command,
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), ThumbError> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    hide_window(command);
    let mut child = command.spawn()?;
    let outcome = wait(&mut child, Instant::now() + timeout, cancelled);
    if outcome.is_err() {
        // Both fail only if the child is gone already.
        let _ = child.kill();
        let _ = child.wait();
    }
    Ok(outcome?)
}

fn wait(child: &mut Child, deadline: Instant, cancelled: &dyn Fn() -> bool) -> io::Result<()> {
    loop {
        if let Some(status) = child.try_wait()? {
            return status
                .success()
                .then_some(())
                .ok_or_else(|| io::Error::other(format!("renderer failed: {status}")));
        }
        if cancelled() {
            return Err(ErrorKind::Interrupted.into());
        }
        if Instant::now() >= deadline {
            return Err(ErrorKind::TimedOut.into());
        }
        thread::sleep(POLL);
    }
}

#[cfg(windows)]
fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_window(_command: &mut Command) {}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;

    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    fn kind(result: Result<(), ThumbError>) -> ErrorKind {
        match result {
            Err(ThumbError::Io(e)) => e.kind(),
            other => panic!("not an I/O error: {other:?}"),
        }
    }

    const LONG: Duration = Duration::from_secs(20);

    #[test]
    fn a_successful_exit_is_ok() {
        assert!(run(&mut shell("exit 0"), LONG, &|| false).is_ok());
    }

    #[test]
    fn a_failing_exit_is_an_error() {
        assert_eq!(
            kind(run(&mut shell("exit 3"), LONG, &|| false)),
            ErrorKind::Other
        );
    }

    #[test]
    fn a_child_over_the_timeout_is_killed() {
        let start = Instant::now();
        let result = run(
            &mut shell("exec sleep 30"),
            Duration::from_millis(50),
            &|| false,
        );
        assert_eq!(kind(result), ErrorKind::TimedOut);
        assert!(start.elapsed() < LONG);
    }

    #[test]
    fn a_cancelled_child_is_killed_and_reaped() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let mut command = shell("echo $$ > \"$0\"; exec sleep 30");
        command.arg(&pid_file);
        let pid = || fs::read_to_string(&pid_file).unwrap_or_default();
        let result = run(&mut command, LONG, &|| pid().ends_with('\n'));
        assert_eq!(kind(result), ErrorKind::Interrupted);
        // A zombie would still be listed.
        if cfg!(target_os = "linux") {
            assert!(!std::path::Path::new("/proc").join(pid().trim()).exists());
        }
    }
}
