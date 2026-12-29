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
