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

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(config: ServerConfig) -> ServerProfile {
        ServerProfile {
            id: ServerId::new("srv-1").unwrap(),
            name: "Work".to_owned(),
            color: Some("blue".to_owned()),
            icon: Some("server".to_owned()),
            starting_folder: RemotePath::new("/data").unwrap(),
            config,
        }
    }

    fn configs() -> Vec<ServerConfig> {
        vec![
            ServerConfig::Ssh {
                host_or_alias: "me@box".to_owned(),
                port: Some(2222),
            },
            ServerConfig::Ssh {
                host_or_alias: "alias".to_owned(),
                port: None,
            },
            ServerConfig::Ftp {
                host: "ftp.example.com".to_owned(),
                port: Some(2121),
                security: FtpSecurity::Implicit,
                user: "bob".to_owned(),
                anonymous: false,
                root: "/pub".to_owned(),
            },
            ServerConfig::WebDav {
                preset: WebDavPreset::Nextcloud,
                address: "https://cloud".to_owned(),
                user: "me".to_owned(),
                anonymous: false,
                root: String::new(),
            },
            ServerConfig::S3 {
                preset: S3Preset::MinIO,
                bucket: "b".to_owned(),
                region: "r".to_owned(),
                endpoint: "http://minio:9000".to_owned(),
                account_id: "a".to_owned(),
                access_key_id: "AKIA".to_owned(),
                temporary: true,
                prefix: "p".to_owned(),
            },
            ServerConfig::GoogleDrive {
                account_email: "me@gmail.com".to_owned(),
                client_id: "cid".to_owned(),
            },
        ]
    }

    #[test]
    fn every_profile_survives_a_toml_round_trip() {
        for config in configs() {
            let original = profile(config);
            let text = toml::to_string(&original).unwrap();
            assert_eq!(
                toml::from_str::<ServerProfile>(&text).unwrap(),
                original,
                "{text}"
            );
        }
    }

    #[test]
    fn optional_fields_are_omitted_when_unset() {
        let mut bare = profile(ServerConfig::Ssh {
            host_or_alias: "h".to_owned(),
            port: None,
        });
        bare.color = None;
        bare.icon = None;
        let text = toml::to_string(&bare).unwrap();
        for key in ["color", "icon", "port"] {
            assert!(!text.contains(key), "{key} in {text}");
        }
    }

    #[test]
    fn config_kind_is_stored_as_snake_case_tag() {
        let text = toml::to_string(&profile(ServerConfig::GoogleDrive {
            account_email: String::new(),
            client_id: String::new(),
        }))
        .unwrap();
        assert!(text.contains("kind = \"google_drive\""), "{text}");
    }

    #[test]
    fn minimal_documents_get_defaults() {
        let ftp: ServerProfile =
            toml::from_str("id = \"a\"\nname = \"n\"\n[config]\nkind = \"ftp\"\nhost = \"h\"\n")
                .unwrap();
        assert_eq!(ftp.starting_folder, RemotePath::root());
        let ServerConfig::Ftp {
            security,
            anonymous,
            user,
            root,
            port,
            ..
        } = ftp.config
        else {
            panic!("not ftp");
        };
        assert_eq!(
            (security, anonymous, user.as_str(), root.as_str(), port),
            (FtpSecurity::Explicit, false, "", "", None)
        );
    }

    #[test]
    fn minimal_s3_and_webdav_default_their_presets() {
        let s3: ServerConfig = toml::from_str("kind = \"s3\"\nbucket = \"b\"\n").unwrap();
        assert!(matches!(
            s3,
            ServerConfig::S3 {
                preset: S3Preset::Aws,
                temporary: false,
                ..
            }
        ));
        let dav: ServerConfig =
            toml::from_str("kind = \"web_dav\"\naddress = \"https://h\"\n").unwrap();
        assert!(matches!(
            dav,
            ServerConfig::WebDav {
                preset: WebDavPreset::Generic,
                ..
            }
        ));
    }

    #[test]
    fn unknown_kind_is_rejected() {
        assert!(toml::from_str::<ServerConfig>("kind = \"gopher\"\n").is_err());
    }

    #[test]
    fn kind_maps_to_the_provider() {
        let kinds: Vec<ProviderKind> = configs().iter().map(ServerConfig::kind).collect();
        assert_eq!(
            kinds,
            [
                ProviderKind::Sftp,
                ProviderKind::Sftp,
                ProviderKind::Ftp,
                ProviderKind::WebDav,
                ProviderKind::S3,
                ProviderKind::GoogleDrive
            ]
        );
        assert_eq!(profile(configs().remove(2)).kind(), ProviderKind::Ftp);
    }

    #[test]
    fn secret_names_per_kind() {
        let names: Vec<&[&str]> = configs().iter().map(secret_names).collect();
        assert_eq!(
            names,
            [
                &[][..],
                &[][..],
                &["password"][..],
                &["password"][..],
                &["secret_access_key", "session_token"][..],
                &["client_secret", "refresh_token"][..],
            ]
        );
    }

    #[test]
    fn permanent_s3_keys_need_no_session_token() {
        let config = ServerConfig::S3 {
            preset: S3Preset::Aws,
            bucket: "b".to_owned(),
            region: String::new(),
            endpoint: String::new(),
            account_id: String::new(),
            access_key_id: String::new(),
            temporary: false,
            prefix: String::new(),
        };
        assert_eq!(profile(config).secret_names(), &["secret_access_key"]);
    }
}
