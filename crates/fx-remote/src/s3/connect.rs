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
