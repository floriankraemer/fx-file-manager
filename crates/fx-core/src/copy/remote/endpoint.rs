use crate::fs::LocalFs;
use crate::location::{Location, RemoteLocation};
use crate::remote_path::RemotePath;
use crate::{FileSystem, FsError, FsResult, ServerId};
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One side of a transfer: a path on a file system, with the server that owns it (`None` on this machine).
#[derive(Clone)]
pub struct Endpoint {
    location: Location,
    fs: Arc<dyn FileSystem>,
    path: RemotePath,
    server: Option<ServerId>,
}

impl Endpoint {
    pub fn local(path: &Path) -> io::Result<Self> {
        Ok(Self {
            location: Location::Local(path.to_path_buf()),
            fs: Arc::new(LocalFs),
            path: LocalFs::remote_path(path)?,
            server: None,
        })
    }

    pub fn remote(location: RemoteLocation, fs: Arc<dyn FileSystem>) -> Self {
        Self {
            path: location.path.clone(),
            server: Some(location.server.clone()),
            location: Location::Remote(location),
            fs,
        }
    }

    pub fn location(&self) -> &Location {
        &self.location
    }

    pub(super) fn fs(&self) -> &dyn FileSystem {
        self.fs.as_ref()
    }

    pub(super) fn path(&self) -> &RemotePath {
        &self.path
    }

    pub(super) fn name(&self) -> &OsStr {
        match &self.location {
            Location::Local(path) => path.file_name().unwrap_or_default(),
            Location::Remote(remote) => remote.path.file_name().unwrap_or_default().as_ref(),
        }
    }

    /// What reports and conflict prompts show: the local path, or the remote URL.
    pub(super) fn shown(&self) -> PathBuf {
        match &self.location {
            Location::Local(path) => path.clone(),
            Location::Remote(remote) => PathBuf::from(remote.to_string()),
        }
    }

    pub(super) fn child(&self, name: &OsStr) -> io::Result<Self> {
        let text = name
            .to_str()
            .ok_or_else(|| invalid("the name is not valid text"))?;
        let on_windows = cfg!(windows) && matches!(self.location, Location::Local(_));
        check_component(text, on_windows).map_err(io_error)?;
        let path = self.path.join(text).map_err(|e| invalid(&e.to_string()))?;
        let location = match &self.location {
            Location::Local(dir) => Location::Local(dir.join(name)),
            Location::Remote(remote) => Location::Remote(RemoteLocation {
                path: path.clone(),
                ..remote.clone()
            }),
        };
        Ok(Self {
            location,
            path,
            ..self.clone()
        })
    }

    /// The entry `name` beside this one.
    pub(super) fn sibling(&self, name: &OsStr) -> io::Result<Self> {
        let parent = self
            .parent()
            .ok_or_else(|| invalid("a root has no siblings"))?;
        parent.child(name)
    }

    fn parent(&self) -> Option<Self> {
        let location = self.location.parent()?;
        Some(Self {
            location,
            path: self.path.parent()?,
            ..self.clone()
        })
    }

    pub(super) fn server(&self) -> Option<&ServerId> {
        self.server.as_ref()
    }

    pub(super) fn max_streams(&self) -> Option<usize> {
        self.fs.caps().max_streams
    }

    pub(super) fn on_same_server(&self, other: &Self) -> bool {
        self.server.is_some() && self.server == other.server
    }

    pub(super) fn is_same_entry(&self, other: &Self) -> bool {
        self.server == other.server && self.path == other.path
    }

    pub(super) fn is_inside(&self, ancestor: &Self) -> bool {
        self.on_same_server(ancestor) && inside(&self.path, &ancestor.path)
    }
}

#[cfg(test)]
mod tests;

fn inside(path: &RemotePath, ancestor: &RemotePath) -> bool {
    let (path, ancestor) = (path.as_str(), ancestor.as_str());
    path == ancestor
        || path
            .strip_prefix(ancestor)
            .is_some_and(|rest| ancestor.ends_with('/') || rest.starts_with('/'))
}

/// Names come from server listings and must stay one step below their folder. Backslash and colon only
/// separate or redirect on a Windows destination.
fn check_component(name: &str, windows_destination: bool) -> FsResult<()> {
    let bad = match name {
        "" | "." | ".." => true,
        _ => name.contains(['/', '\0']) || (windows_destination && name.contains(['\\', ':'])),
    };
    if bad {
        return Err(FsError::Protocol(format!(
            "refusing the unsafe entry name {name:?}"
        )));
    }
    Ok(())
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason.to_owned())
}

/// The error as an I/O error, so it flows through the engine's shared report.
pub(super) fn io_error(e: FsError) -> io::Error {
    let kind = match &e {
        FsError::Io(inner) => return io::Error::new(inner.kind(), inner.to_string()),
        FsError::NotFound => io::ErrorKind::NotFound,
        FsError::PermissionDenied | FsError::Auth(_) => io::ErrorKind::PermissionDenied,
        FsError::AlreadyExists => io::ErrorKind::AlreadyExists,
        FsError::Unsupported => io::ErrorKind::Unsupported,
        FsError::Connection(_) => io::ErrorKind::ConnectionAborted,
        FsError::Tls(_) | FsError::Protocol(_) => io::ErrorKind::Other,
    };
    io::Error::new(kind, e.to_string())
}
