//! Helpers shared by the unit tests of the providers.

use fx_core::FsError;

/// A short name for the kind of error, so tables of expectations stay flat.
pub fn label(error: &FsError) -> &'static str {
    match error {
        FsError::NotFound => "not_found",
        FsError::PermissionDenied => "denied",
        FsError::AlreadyExists => "exists",
        FsError::Unsupported => "unsupported",
        FsError::Connection(_) => "connection",
        FsError::Auth(_) => "auth",
        FsError::Tls(_) => "tls",
        FsError::Protocol(_) => "protocol",
        FsError::Io(_) => "io",
    }
}
