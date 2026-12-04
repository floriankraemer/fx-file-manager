//! Turning a saved profile and its secrets into a live session.

use super::WebDavFs;
use super::endpoint::Endpoint;
use super::http::{Call, Credentials, Session, ensure_success};
use crate::endpoints::nextcloud_webdav_address;
use crate::profile::{ServerConfig, ServerProfile, WebDavPreset};
use crate::runtime::RemoteRuntime;
use crate::secrets::Secrets;
use fx_core::{FileSystem, FsError, FsResult};
use reqwest::redirect::Policy;
use std::sync::Arc;
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(60);

pub(crate) fn connect(
    profile: &ServerProfile,
    secrets: &Secrets,
    runtime: &'static RemoteRuntime,
) -> FsResult<Arc<dyn FileSystem>> {
    let ServerConfig::WebDav {
        preset,
        address,
        user,
        anonymous,
        root,
    } = &profile.config
    else {
        return Err(FsError::Protocol("not a WebDAV server".to_owned()));
    };
    let address = full_address(*preset, address, user)?;
    let endpoint = Endpoint::parse(&address, root).map_err(FsError::Protocol)?;
    let credentials = credentials(*anonymous, user, secrets);
    let session = Arc::new(Session::new(
        build_client()?,
        endpoint,
        credentials,
        runtime,
    ));
    probe_root(&session)?;
    Ok(Arc::new(WebDavFs::new(session)))
}

fn full_address(preset: WebDavPreset, address: &str, user: &str) -> FsResult<String> {
    match preset {
        WebDavPreset::Generic => Ok(address.to_owned()),
        WebDavPreset::Nextcloud => nextcloud_webdav_address(address, user).ok_or_else(|| {
            FsError::Protocol("a Nextcloud server needs its address and a user name".to_owned())
        }),
    }
}

fn credentials(anonymous: bool, user: &str, secrets: &Secrets) -> Option<Credentials> {
    if anonymous || user.is_empty() {
        return None;
    }
    Some(Credentials {
        user: user.to_owned(),
        password: secrets.get("password").unwrap_or_default().to_owned(),
    })
}

fn build_client() -> FsResult<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .user_agent(concat!("fx-explorer/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(super::http::transport_error)
}

/// Fails now, with the precise reason, when the address or the credentials are wrong.
fn probe_root(session: &Session) -> FsResult<()> {
    session.block(async {
        let url = session.endpoint.url(&fx_core::RemotePath::root(), true);
        let call = Call::new("PROPFIND", url).header("Depth", "0");
        ensure_success(session.send(&call).await?).map(drop)
    })
}
