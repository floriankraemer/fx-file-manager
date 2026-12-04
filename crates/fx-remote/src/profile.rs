//! What the user saves about a server. Secrets are never part of a profile.

use fx_core::{ProviderKind, RemotePath, ServerId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FtpSecurity {
    /// Starts plain and upgrades with `AUTH TLS`; never falls back to plain on failure.
    #[default]
    Explicit,
    /// TLS from the first byte.
    Implicit,
    Plain,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebDavPreset {
    Nextcloud,
    #[default]
    Generic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum S3Preset {
    #[default]
    Aws,
    R2,
    B2,
    MinIO,
    Other,
}

/// Per-protocol settings. Field names are the stored keys.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ServerConfig {
    Ssh {
        /// An `~/.ssh/config` alias, a host, `user@host` or `user@host:port`.
        host_or_alias: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
    },
    Ftp {
        host: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
        #[serde(default)]
        security: FtpSecurity,
        #[serde(default)]
        user: String,
        #[serde(default)]
        anonymous: bool,
        #[serde(default)]
        root: String,
    },
    WebDav {
        #[serde(default)]
        preset: WebDavPreset,
        address: String,
        #[serde(default)]
        user: String,
        #[serde(default)]
        anonymous: bool,
        #[serde(default)]
        root: String,
    },
    S3 {
        #[serde(default)]
        preset: S3Preset,
        bucket: String,
        #[serde(default)]
        region: String,
        /// Only used by the MinIO and Other presets; see [`crate::s3_endpoint`].
        #[serde(default)]
        endpoint: String,
        /// Cloudflare R2 account id.
        #[serde(default)]
        account_id: String,
        #[serde(default)]
        access_key_id: String,
        /// The credentials come with a session token.
        #[serde(default)]
        temporary: bool,
        #[serde(default)]
        prefix: String,
    },
    GoogleDrive {
        account_email: String,
        client_id: String,
    },
}

impl ServerConfig {
    pub fn kind(&self) -> ProviderKind {
        match self {
            Self::Ssh { .. } => ProviderKind::Sftp,
            Self::Ftp { .. } => ProviderKind::Ftp,
            Self::WebDav { .. } => ProviderKind::WebDav,
            Self::S3 { .. } => ProviderKind::S3,
            Self::GoogleDrive { .. } => ProviderKind::GoogleDrive,
        }
    }
}

/// Names of the secrets a server of this kind keeps in the keychain. SSH keeps none: it uses the agent.
pub fn secret_names(config: &ServerConfig) -> &'static [&'static str] {
    match config {
        ServerConfig::Ssh { .. } => &[],
        ServerConfig::Ftp { .. } | ServerConfig::WebDav { .. } => &["password"],
        ServerConfig::S3 { temporary, .. } if *temporary => &["secret_access_key", "session_token"],
        ServerConfig::S3 { .. } => &["secret_access_key"],
        ServerConfig::GoogleDrive { .. } => &["client_secret", "refresh_token"],
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerProfile {
    pub id: ServerId,
    pub name: String,
    /// A name from the UI's colour palette.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// A name from the UI's icon set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default = "RemotePath::root")]
    pub starting_folder: RemotePath,
    pub config: ServerConfig,
}

impl ServerProfile {
    pub fn kind(&self) -> ProviderKind {
        self.config.kind()
    }

    pub fn secret_names(&self) -> &'static [&'static str] {
        secret_names(&self.config)
    }
}
