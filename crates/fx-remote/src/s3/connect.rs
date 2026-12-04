//! Turns a saved profile and its secrets into a verified session.

use super::keys::normalize_prefix;
use super::session::Session;
use crate::endpoints::s3_endpoint;
use crate::profile::{S3Preset, ServerConfig, ServerProfile};
use crate::runtime::RemoteRuntime;
use crate::secrets::Secrets;
use fx_core::{FsError, FsResult};
use reqwest::redirect::Policy;
use rusty_s3::{Bucket, Credentials, UrlStyle};
use std::time::Duration;
use url::Url;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const STALL_TIMEOUT: Duration = Duration::from_secs(60);

/// R2 signs for the pseudo-region `auto`; the others default like [`s3_endpoint`] does.
fn signing_region(preset: S3Preset, region: &str) -> String {
    let region = region.trim();
    if !region.is_empty() {
        return region.to_owned();
    }
    match preset {
        S3Preset::R2 => "auto",
        _ => "us-east-1",
    }
    .to_owned()
}

/// Virtual-host addressing breaks TLS for dotted bucket names and does not exist on custom endpoints.
fn url_style(preset: S3Preset, bucket: &str) -> UrlStyle {
    if preset == S3Preset::Aws && !bucket.contains('.') {
        return UrlStyle::VirtualHost;
    }
    UrlStyle::Path
}

fn credentials(access_key_id: &str, temporary: bool, secrets: &Secrets) -> FsResult<Credentials> {
    let key = access_key_id.trim();
    let secret = secrets.get("secret_access_key").unwrap_or_default();
    if key.is_empty() || secret.is_empty() {
        return Err(FsError::Auth("the access key is incomplete".to_owned()));
    }
    if !temporary {
        return Ok(Credentials::new(key, secret));
    }
    let token = secrets.get("session_token").unwrap_or_default();
    if token.is_empty() {
        return Err(FsError::Auth("the session token is missing".to_owned()));
    }
    Ok(Credentials::new_with_token(key, secret, token))
}

fn bucket_of(config: &ServerConfig) -> FsResult<Bucket> {
    let ServerConfig::S3 {
        preset,
        bucket,
        region,
        endpoint,
        account_id,
        ..
    } = config
    else {
        return Err(FsError::Unsupported);
    };
    let bucket = bucket.trim();
    if bucket.is_empty() {
        return Err(FsError::Protocol("the bucket name is empty".to_owned()));
    }
    let address = s3_endpoint(*preset, region, account_id, endpoint)
        .ok_or_else(|| FsError::Protocol("the endpoint is incomplete".to_owned()))?;
    let url = Url::parse(&address)
        .map_err(|e| FsError::Protocol(format!("the endpoint is not a valid URL: {e}")))?;
    let region = signing_region(*preset, region);
    Bucket::new(url, url_style(*preset, bucket), bucket.to_owned(), region)
        .map_err(|e| FsError::Protocol(format!("the endpoint cannot be used: {e}")))
}

fn client() -> FsResult<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(STALL_TIMEOUT)
        .user_agent(concat!("fx-explorer/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| FsError::Protocol(format!("the HTTP client could not start: {e}")))
}

/// Builds the session and proves the credentials by listing one key below the starting prefix.
pub(super) fn open(
    profile: &ServerProfile,
    secrets: &Secrets,
    rt: &'static RemoteRuntime,
) -> FsResult<Session> {
    let ServerConfig::S3 {
        access_key_id,
        temporary,
        prefix,
        ..
    } = &profile.config
    else {
        return Err(FsError::Unsupported);
    };
    let creds = credentials(access_key_id, *temporary, secrets)?;
    let bucket = bucket_of(&profile.config)?;
    let _enter = rt.handle().enter();
    let session = Session::new(rt, client()?, bucket, creds, normalize_prefix(prefix));
    session.block(session.probe_root())?;
    Ok(session)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secrets(secret: &str, token: &str) -> Secrets {
        Secrets::new()
            .with("secret_access_key", secret)
            .with("session_token", token)
    }

    #[test]
    fn signing_regions() {
        assert_eq!(signing_region(S3Preset::R2, ""), "auto");
        assert_eq!(signing_region(S3Preset::Aws, " "), "us-east-1");
        assert_eq!(signing_region(S3Preset::MinIO, ""), "us-east-1");
        assert_eq!(signing_region(S3Preset::R2, " eu "), "eu");
    }

    #[test]
    fn only_plain_aws_buckets_use_virtual_hosts() {
        assert!(matches!(
            url_style(S3Preset::Aws, "bucket"),
            UrlStyle::VirtualHost
        ));
        assert!(matches!(
            url_style(S3Preset::Aws, "my.bucket"),
            UrlStyle::Path
        ));
        for preset in [S3Preset::R2, S3Preset::B2, S3Preset::MinIO, S3Preset::Other] {
            assert!(
                matches!(url_style(preset, "bucket"), UrlStyle::Path),
                "{preset:?}"
            );
        }
    }

    #[test]
    fn credentials_need_key_and_secret() {
        assert!(matches!(
            credentials("", false, &secrets("s", "")),
            Err(FsError::Auth(_))
        ));
        assert!(matches!(
            credentials("k", false, &secrets("", "")),
            Err(FsError::Auth(_))
        ));
        assert!(credentials(" k ", false, &secrets("s", "")).is_ok());
    }

    #[test]
    fn temporary_credentials_need_a_session_token() {
        assert!(
            matches!(credentials("k", true, &secrets("s", "")), Err(FsError::Auth(t)) if t.contains("token"))
        );
        let creds = credentials("k", true, &secrets("s", "t")).unwrap();
        assert_eq!(creds.token(), Some("t"));
    }

    fn s3(preset: S3Preset, bucket: &str, endpoint: &str) -> ServerConfig {
        ServerConfig::S3 {
            preset,
            bucket: bucket.to_owned(),
            region: String::new(),
            endpoint: endpoint.to_owned(),
            account_id: String::new(),
            access_key_id: String::new(),
            temporary: false,
            prefix: String::new(),
        }
    }

    #[test]
    fn the_bucket_is_built_from_the_preset() {
        let bucket = bucket_of(&s3(S3Preset::Aws, " data ", "")).unwrap();
        assert_eq!(bucket.name(), "data");
        assert_eq!(bucket.region(), "us-east-1");
        assert_eq!(
            bucket.base_url().as_str(),
            "https://data.s3.us-east-1.amazonaws.com/"
        );
    }

    #[test]
    fn bucket_errors_name_the_problem() {
        assert!(
            matches!(bucket_of(&s3(S3Preset::Aws, " ", "")), Err(FsError::Protocol(t)) if t.contains("empty"))
        );
        assert!(
            matches!(bucket_of(&s3(S3Preset::R2, "b", "")), Err(FsError::Protocol(t)) if t.contains("incomplete"))
        );
        assert!(
            matches!(bucket_of(&s3(S3Preset::Other, "b", "http://[::")), Err(FsError::Protocol(t)) if t.contains("valid URL"))
        );
        assert!(matches!(
            bucket_of(&ServerConfig::Ssh {
                host_or_alias: "h".into(),
                port: None
            }),
            Err(FsError::Unsupported)
        ));
    }
}
