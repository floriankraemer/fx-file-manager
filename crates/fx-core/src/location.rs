//! Where a folder or file lives: on this machine or on a configured remote server.

use crate::remote_path::RemotePath;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocationError {
    EmptyPath,
    ControlCharacter,
    EscapesRoot,
    InvalidServerId,
    UnknownScheme(String),
    MissingScheme,
}

impl fmt::Display for LocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPath => f.write_str("the path is empty"),
            Self::ControlCharacter => f.write_str("the path contains a control character"),
            Self::EscapesRoot => f.write_str("the path leaves the root with `..`"),
            Self::InvalidServerId => {
                f.write_str("a server id is made of letters, digits, `.`, `-` and `_`")
            }
            Self::UnknownScheme(scheme) => write!(f, "unknown location scheme `{scheme}`"),
            Self::MissingScheme => {
                f.write_str("a remote location looks like `scheme://server/path`")
            }
        }
    }
}

impl std::error::Error for LocationError {}

/// The kind of server behind a remote location; it names the URL scheme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProviderKind {
    Sftp,
    Ftp,
    WebDav,
    S3,
    GoogleDrive,
}

impl ProviderKind {
    const ALL: [Self; 5] = [
        Self::Sftp,
        Self::Ftp,
        Self::WebDav,
        Self::S3,
        Self::GoogleDrive,
    ];

    pub fn scheme(self) -> &'static str {
        match self {
            Self::Sftp => "sftp",
            Self::Ftp => "ftp",
            Self::WebDav => "webdav",
            Self::S3 => "s3",
            Self::GoogleDrive => "gdrive",
        }
    }

    pub fn from_scheme(scheme: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.scheme() == scheme)
    }
}

/// Stable identifier of a configured server; safe to use as the host part of a URL.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ServerId(String);

impl ServerId {
    pub fn new(id: &str) -> Result<Self, LocationError> {
        let valid = !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
        if !valid {
            return Err(LocationError::InvalidServerId);
        }
        Ok(Self(id.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Serialize for ServerId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ServerId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::new(&text).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for ServerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RemoteLocation {
    pub kind: ProviderKind,
    pub server: ServerId,
    pub path: RemotePath,
}

impl RemoteLocation {
    pub fn parent(&self) -> Option<Self> {
        Some(Self {
            path: self.path.parent()?,
            ..self.clone()
        })
    }
}

impl fmt::Display for RemoteLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://{}{}", self.kind.scheme(), self.server, self.path)
    }
}

impl FromStr for RemoteLocation {
    type Err = LocationError;

    fn from_str(url: &str) -> Result<Self, Self::Err> {
        let (scheme, rest) = url.split_once("://").ok_or(LocationError::MissingScheme)?;
        let kind = ProviderKind::from_scheme(scheme)
            .ok_or_else(|| LocationError::UnknownScheme(scheme.to_owned()))?;
        let (server, path) = rest.split_once('/').unwrap_or((rest, ""));
        Ok(Self {
            kind,
            server: ServerId::new(server)?,
            path: RemotePath::new(path).or_else(|err| {
                if path.is_empty() {
                    Ok(RemotePath::root())
                } else {
                    Err(err)
                }
            })?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Location {
    Local(PathBuf),
    Remote(RemoteLocation),
}

impl Location {
    pub fn as_local(&self) -> Option<&Path> {
        match self {
            Self::Local(path) => Some(path),
            Self::Remote(_) => None,
        }
    }

    pub fn is_remote(&self) -> bool {
        matches!(self, Self::Remote(_))
    }

    pub fn parent(&self) -> Option<Self> {
        match self {
            Self::Local(path) => path.parent().map(|p| Self::Local(p.to_path_buf())),
            Self::Remote(remote) => remote.parent().map(Self::Remote),
        }
    }

    /// Last path component, or the full location for a root such as `/`, `C:\` or `sftp://server/`.
    pub fn title(&self) -> String {
        let name: Option<Cow<str>> = match self {
            Self::Local(path) => path.file_name().map(|n| n.to_string_lossy()),
            Self::Remote(remote) => remote.path.file_name().map(Cow::Borrowed),
        };
        name.map_or_else(|| self.to_string(), Cow::into_owned)
    }

    /// Reads a stored or typed form: a URL of a known scheme is remote, anything else a local path.
    pub fn parse(text: &str) -> Result<Self, LocationError> {
        let is_remote = text
            .split_once("://")
            .is_some_and(|(scheme, _)| ProviderKind::from_scheme(scheme).is_some());
        if is_remote {
            return text.parse().map(Self::Remote);
        }
        Ok(Self::Local(PathBuf::from(text)))
    }
}

impl PartialEq<PathBuf> for Location {
    fn eq(&self, other: &PathBuf) -> bool {
        self.as_local() == Some(other.as_path())
    }
}

impl From<PathBuf> for Location {
    fn from(path: PathBuf) -> Self {
        Self::Local(path)
    }
}

impl From<&Path> for Location {
    fn from(path: &Path) -> Self {
        Self::Local(path.to_path_buf())
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Local(path) => path.display().fmt(f),
            Self::Remote(remote) => remote.fmt(f),
        }
    }
}

/// A local location serializes exactly like the `PathBuf` it wraps, so files written before remote locations still load.
impl Serialize for Location {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Local(path) => path.serialize(serializer),
            Self::Remote(remote) => serializer.collect_str(remote),
        }
    }
}

impl<'de> Deserialize<'de> for Location {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}
