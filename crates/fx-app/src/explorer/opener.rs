//! Handing files to the operating system's default or chosen application.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

#[cfg(target_os = "windows")]
const OPENER: &str = "explorer";
#[cfg(target_os = "macos")]
const OPENER: &str = "open";
#[cfg(all(unix, not(target_os = "macos")))]
const OPENER: &str = "xdg-open";

/// Spawns the OS opener and does not wait for it. The child is not reaped; a waiter thread would be needed if opens become frequent.
// ponytail: unreaped child per open; add a reaper thread if opens get frequent
pub fn open_with_system(path: &Path) -> io::Result<()> {
    spawn_opener(fx_core::system_program(OPENER)?, path)
}

fn spawn_opener(program: PathBuf, path: &Path) -> io::Result<()> {
    log::debug!("opening {} with {}", path.display(), program.display());
    Command::new(program)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|mut child| {
            // Reap the child so it does not linger as a zombie.
            thread::spawn(move || child.wait());
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opener_is_started_with_the_path_and_a_missing_one_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        // This test binary stands in for the opener: the path is a test filter that matches nothing.
        let stand_in = std::env::current_exe().unwrap();
        assert!(spawn_opener(stand_in, &dir.path().join("fx-no-such-test")).is_ok());
        assert!(spawn_opener(dir.path().join("missing"), dir.path()).is_err());
    }
}
