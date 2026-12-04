use std::fmt;
use std::io;

pub type FsResult<T> = Result<T, FsError>;

#[derive(Debug)]
pub enum FsError {
    NotFound,
    PermissionDenied,
    AlreadyExists,
    /// The provider has no such operation; see [`super::Caps`].
    Unsupported,
    /// The connection dropped or could not be made; the detail is for logs and tooltips.
    Connection(String),
    /// The server rejected the credentials.
    Auth(String),
    Tls(String),
    /// The server answered something the provider could not make sense of, or refused with a reason.
    Protocol(String),
    Io(io::Error),
}

impl FsError {
    /// True when the session is gone and retrying needs a new connection.
    pub fn is_connection_lost(&self) -> bool {
        matches!(self, Self::Connection(_))
    }
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("no such file or directory"),
            Self::PermissionDenied => f.write_str("permission denied"),
            Self::AlreadyExists => f.write_str("already exists"),
            Self::Unsupported => f.write_str("not supported by this server"),
            Self::Connection(detail) => write!(f, "connection lost: {detail}"),
            Self::Auth(detail) => write!(f, "authentication failed: {detail}"),
            Self::Tls(detail) => write!(f, "TLS error: {detail}"),
            Self::Protocol(detail) => write!(f, "protocol error: {detail}"),
            Self::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for FsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for FsError {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::PermissionDenied => Self::PermissionDenied,
            io::ErrorKind::AlreadyExists => Self::AlreadyExists,
            io::ErrorKind::Unsupported => Self::Unsupported,
            io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::NotConnected
            | io::ErrorKind::TimedOut
            | io::ErrorKind::UnexpectedEof => Self::Connection(e.to_string()),
            _ => Self::Io(e),
        }
    }
}

#[cfg(test)]
mod tests;

impl From<crate::list::ListError> for FsError {
    fn from(e: crate::list::ListError) -> Self {
        use crate::list::ListError;
        match e {
            ListError::NotFound(_) => Self::NotFound,
            ListError::PermissionDenied(_) => Self::PermissionDenied,
            ListError::NotADirectory(_) => Self::Io(io::Error::from(io::ErrorKind::NotADirectory)),
            ListError::Io(_, e) => e.into(),
        }
    }
}
