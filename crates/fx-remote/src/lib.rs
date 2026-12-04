//! fx-remote: remote file system providers behind [`fx_core::FileSystem`].
//!
//! Owns one Tokio runtime on its own threads. Everything public is blocking, so callers need no async runtime.

mod connector;
mod endpoints;
#[cfg(feature = "ftp")]
mod ftp;
#[cfg(feature = "gdrive")]
mod gdrive;
mod paste;
mod profile;
mod provider;
mod runtime;
#[cfg(feature = "s3")]
mod s3;
mod secrets;
#[cfg(feature = "sftp")]
mod sftp;
#[cfg(test)]
mod test_support;
#[cfg(feature = "webdav")]
mod webdav;

pub use connector::Connector;
pub use endpoints::{ftp_default_port, nextcloud_webdav_address, s3_endpoint};
#[cfg(feature = "gdrive")]
pub use gdrive::{SignedIn, cancel_sign_in, revoke_sign_in, sign_in};
pub use paste::{Pasted, ServerDraft, parse_pasted, parse_user_at_host};
pub use profile::{FtpSecurity, S3Preset, ServerConfig, ServerProfile, WebDavPreset, secret_names};
pub use provider::{ConnectReport, connect, connector, test_connection};
pub use runtime::{RemoteRuntime, runtime};
pub use secrets::{
    SecretError, Secrets, delete_secret, delete_secrets, load_secrets, store_secret,
    store_secrets_unless_blank,
};
#[cfg(feature = "sftp")]
pub use sftp::ssh_terminal_command;
