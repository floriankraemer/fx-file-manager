//! Transport on Linux and macOS: a Unix domain socket only its owner can use.

use crate::settings::config_dir;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

pub type Stream = UnixStream;

const SOCKET: &str = "fx-instance.sock";
const LOCK: &str = "fx-instance.lock";

#[derive(Clone, Debug)]
pub struct Address(pub PathBuf);

impl Address {
    /// `$XDG_RUNTIME_DIR` is private to the user; without it the config directory is used.
    pub fn of_user() -> Option<Self> {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute());
        let dir = runtime.or_else(|| Some(config_dir()?.join("fx")))?;
        Some(Self(dir.join(SOCKET)))
    }

    pub fn lock_path(&self) -> PathBuf {
        self.0.with_file_name(LOCK)
    }
}

pub struct Listener(UnixListener);

impl Listener {
    /// The caller holds the instance lock, so a socket file that is still there is stale.
    pub fn bind(address: &Address) -> io::Result<Self> {
        if let Some(parent) = address.0.parent() {
            fs::create_dir_all(parent)?;
            restrict(parent, 0o700);
        }
        match fs::remove_file(&address.0) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let listener = UnixListener::bind(&address.0)?;
        restrict(&address.0, 0o600);
        Ok(Self(listener))
    }

    pub fn accept(&mut self) -> io::Result<Stream> {
        Ok(self.0.accept()?.0)
    }
}

/// Tightens a directory or socket we own; one we do not own is left alone, the socket's own mode still protects it.
fn restrict(path: &std::path::Path, mode: u32) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if meta.permissions().mode() & 0o777 == mode {
        return;
    }
    if let Err(e) = fs::set_permissions(path, fs::Permissions::from_mode(mode)) {
        log::debug!("cannot restrict {}: {e}", path.display());
    }
}

pub fn connect(address: &Address) -> io::Result<Stream> {
    UnixStream::connect(&address.0)
}

/// Nothing to flush: the kernel keeps written bytes for the peer after we close.
pub fn finish(_: &mut Stream) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restricting_a_missing_path_does_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        restrict(&missing, 0o600);
        assert!(!missing.exists());
    }
}
