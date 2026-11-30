//! Where a file came from. Windows and macOS mark downloads, and warn before running them; what is
//! extracted from a marked archive must carry the same mark.

use std::io;
use std::path::Path;

/// The mark of an archive file, if it has one.
pub(super) struct Origin(Option<Vec<u8>>);

impl Origin {
    pub(super) fn of(archive: &Path) -> Self {
        Self(os::read(archive))
    }

    pub(super) fn mark(&self, file: &Path) -> io::Result<()> {
        match &self.0 {
            Some(mark) => os::write(file, mark),
            None => Ok(()),
        }
    }
}

#[cfg(windows)]
mod os {
    use std::ffi::OsString;
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};

    /// The alternate data stream browsers attach to downloads.
    fn stream(path: &Path) -> PathBuf {
        let mut name = OsString::from(path);
        name.push(":Zone.Identifier");
        name.into()
    }

    pub(super) fn read(path: &Path) -> Option<Vec<u8>> {
        fs::read(stream(path)).ok()
    }

    pub(super) fn write(path: &Path, mark: &[u8]) -> io::Result<()> {
        fs::write(stream(path), mark)
    }
}

#[cfg(target_os = "macos")]
mod os {
    use rustix::fs::{XattrFlags, getxattr, setxattr};
    use std::io;
    use std::path::Path;

    const QUARANTINE: &str = "com.apple.quarantine";

    pub(super) fn read(path: &Path) -> Option<Vec<u8>> {
        // The value is a short "flags;time;agent;id" line.
        let mut value = vec![0; 4096];
        let len = getxattr(path, QUARANTINE, &mut value[..]).ok()?;
        value.truncate(len);
        Some(value)
    }

    pub(super) fn write(path: &Path, mark: &[u8]) -> io::Result<()> {
        Ok(setxattr(path, QUARANTINE, mark, XattrFlags::empty())?)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod os {
    use std::io;
    use std::path::Path;

    pub(super) fn read(_: &Path) -> Option<Vec<u8>> {
        None
    }

    pub(super) fn write(_: &Path, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
}
