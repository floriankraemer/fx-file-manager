//! Registry from a provider kind to the code that opens a connection of that kind.

use crate::connector::Connector;
#[cfg(not(feature = "sftp"))]
use crate::connector::unavailable as connect_sftp;
#[cfg(not(feature = "ftp"))]
use crate::connector::unavailable as connect_ftp;
#[cfg(not(feature = "webdav"))]
use crate::connector::unavailable as connect_webdav;
#[cfg(not(feature = "s3"))]
use crate::connector::unavailable as connect_s3;
#[cfg(not(feature = "gdrive"))]
use crate::connector::unavailable as connect_gdrive;
#[cfg(feature = "ftp")]
use crate::ftp::connect as connect_ftp;
#[cfg(feature = "gdrive")]
use crate::gdrive::connect as connect_gdrive;
use crate::profile::ServerProfile;
use crate::runtime;
#[cfg(feature = "s3")]
use crate::s3::connect as connect_s3;
use crate::secrets::Secrets;
#[cfg(feature = "sftp")]
use crate::sftp::connect as connect_sftp;
#[cfg(feature = "webdav")]
use crate::webdav::connect as connect_webdav;
use fx_core::{FileSystem, FsResult, ProviderKind, RemotePath};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The connector of `kind`, which fails with [`FsError::Unsupported`] when its cargo feature is off.
pub fn connector(kind: ProviderKind) -> Connector {
    match kind {
        ProviderKind::Sftp => connect_sftp,
        ProviderKind::Ftp => connect_ftp,
        ProviderKind::WebDav => connect_webdav,
        ProviderKind::S3 => connect_s3,
        ProviderKind::GoogleDrive => connect_gdrive,
        ProviderKind::Portable => crate::connector::unavailable,
    }
}

pub fn connect(profile: &ServerProfile, secrets: &Secrets) -> FsResult<Arc<dyn FileSystem>> {
    connector(profile.kind())(profile, secrets, runtime())
}

/// What a successful test tells the form.
#[derive(Clone, Debug)]
pub struct ConnectReport {
    pub elapsed: Duration,
}

/// Connects, lists the starting folder and drops the connection.
pub fn test_connection(profile: &ServerProfile, secrets: &Secrets) -> FsResult<ConnectReport> {
    let started = Instant::now();
    let fs = connect(profile, secrets)?;
    fs.list(&profile_start(profile))?;
    Ok(ConnectReport {
        elapsed: started.elapsed(),
    })
}

fn profile_start(profile: &ServerProfile) -> RemotePath {
    profile.starting_folder.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{FtpSecurity, S3Preset, ServerConfig, WebDavPreset};
    use fx_core::{FsError, ServerId};

    fn profile(config: ServerConfig) -> ServerProfile {
        ServerProfile {
            id: ServerId::new("t").unwrap(),
            name: "t".to_owned(),
            color: None,
            icon: None,
            starting_folder: RemotePath::root(),
            config,
        }
    }

    fn failure(config: ServerConfig, secrets: &Secrets) -> FsError {
        connect(&profile(config), secrets)
            .err()
            .expect("connecting must fail")
    }

    fn s3(access_key_id: &str, bucket: &str, temporary: bool) -> ServerConfig {
        ServerConfig::S3 {
            preset: S3Preset::MinIO,
            bucket: bucket.to_owned(),
            region: String::new(),
            endpoint: "http://127.0.0.1:9".to_owned(),
            account_id: String::new(),
            access_key_id: access_key_id.to_owned(),
            temporary,
            prefix: String::new(),
        }
    }

    #[test]
    fn portable_devices_are_never_dialed() {
        let fs = connector(ProviderKind::Portable)(
            &profile(ServerConfig::Ssh {
                host_or_alias: "h".into(),
                port: None,
            }),
            &Secrets::new(),
            runtime(),
        );
        assert!(matches!(fs.err(), Some(FsError::Unsupported)));
    }

    #[test]
    fn ssh_hosts_that_look_like_options_are_refused_before_ssh_runs() {
        let error = failure(
            ServerConfig::Ssh {
                host_or_alias: "-oProxyCommand=touch /tmp/x".into(),
                port: None,
            },
            &Secrets::new(),
        );
        assert!(matches!(error, FsError::Protocol(text) if text.contains("not a valid SSH host")));
    }

    #[test]
    fn ftp_without_host_or_user_fails_before_any_network_use() {
        let ftp = |host: &str, user: &str| ServerConfig::Ftp {
            host: host.to_owned(),
            port: None,
            security: FtpSecurity::Plain,
            user: user.to_owned(),
            anonymous: false,
            root: String::new(),
        };
        assert!(
            matches!(failure(ftp("  ", "u"), &Secrets::new()), FsError::Connection(text) if text == "no host")
        );
        assert!(matches!(
            failure(ftp("h", " "), &Secrets::new()),
            FsError::Auth(_)
        ));
    }

    #[test]
    fn webdav_rejects_bad_addresses_and_incomplete_nextcloud_forms() {
        let dav = |preset, address: &str, user: &str| ServerConfig::WebDav {
            preset,
            address: address.to_owned(),
            user: user.to_owned(),
            anonymous: false,
            root: String::new(),
        };
        let error = failure(dav(WebDavPreset::Generic, "ftp://h/x", ""), &Secrets::new());
        assert!(matches!(error, FsError::Protocol(text) if text.contains("http")));
        let error = failure(dav(WebDavPreset::Nextcloud, "cloud", ""), &Secrets::new());
        assert!(matches!(error, FsError::Protocol(text) if text.contains("Nextcloud")));
    }

    #[test]
    fn s3_rejects_incomplete_credentials_and_bucket() {
        let secrets = Secrets::new().with("secret_access_key", "s");
        assert!(matches!(
            failure(s3("", "b", false), &secrets),
            FsError::Auth(_)
        ));
        assert!(matches!(
            failure(s3("k", "b", false), &Secrets::new()),
            FsError::Auth(_)
        ));
        let error = failure(s3("k", "b", true), &secrets);
        assert!(matches!(error, FsError::Auth(text) if text.contains("session token")));
        let error = failure(s3("k", "  ", false), &secrets);
        assert!(matches!(error, FsError::Protocol(text) if text.contains("bucket")));
    }

    #[test]
    fn s3_reports_an_unreachable_endpoint_as_a_lost_connection() {
        let secrets = Secrets::new().with("secret_access_key", "s");
        assert!(failure(s3("k", "b", false), &secrets).is_connection_lost());
    }

    #[test]
    fn a_failed_test_connection_reports_the_connect_error() {
        let config = ServerConfig::Ssh {
            host_or_alias: "--x".into(),
            port: None,
        };
        assert!(matches!(
            test_connection(&profile(config), &Secrets::new()),
            Err(FsError::Protocol(_))
        ));
    }

    #[test]
    fn each_connector_rejects_a_profile_of_another_kind() {
        let ssh = profile(ServerConfig::Ssh {
            host_or_alias: "h".into(),
            port: None,
        });
        for kind in [ProviderKind::Ftp, ProviderKind::S3] {
            assert!(
                matches!(
                    connector(kind)(&ssh, &Secrets::new(), runtime()).err(),
                    Some(FsError::Unsupported)
                ),
                "{kind:?}"
            );
        }
        assert!(matches!(
            connector(ProviderKind::WebDav)(&ssh, &Secrets::new(), runtime()).err(),
            Some(FsError::Protocol(_))
        ));
    }
}
