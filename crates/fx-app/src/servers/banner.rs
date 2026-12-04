//! Texts about a remote tab's connection: the lost banner, its diagnostics and the status bar.

use super::ConnectionState;
use crate::{t, tn, tr};
use fx_core::{ProviderKind, RemoteLocation, ServerId};
use fx_remote::{ServerConfig, ServerProfile};
use std::time::Duration;

/// "a moment ago", "2 minutes ago", "3 hours ago", "4 days ago".
pub fn format_age(age: Duration) -> String {
    let secs = age.as_secs();
    match secs {
        0..60 => t("banner.age.moment").to_owned(),
        60..3_600 => tn("banner.age.minutes", secs / 60, &[]),
        3_600..86_400 => tn("banner.age.hours", secs / 3_600, &[]),
        _ => tn("banner.age.days", secs / 86_400, &[]),
    }
}

pub fn provider_label(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Sftp => "SFTP",
        ProviderKind::Ftp => "FTP",
        ProviderKind::WebDav => "WebDAV",
        ProviderKind::S3 => "S3",
        ProviderKind::GoogleDrive => "Google Drive",
        ProviderKind::Portable => "Windows Portable Devices",
    }
}

/// Who the connection is: `user@host`, a bucket, an account.
pub fn profile_identity(profile: &ServerProfile) -> String {
    match &profile.config {
        ServerConfig::Ssh { host_or_alias, .. } => host_or_alias.clone(),
        ServerConfig::Ftp {
            host,
            user,
            anonymous,
            ..
        } => with_user(host, user, *anonymous),
        ServerConfig::WebDav {
            address,
            user,
            anonymous,
            ..
        } => with_user(
            address.split_once("://").map_or(address, |(_, rest)| rest),
            user,
            *anonymous,
        ),
        ServerConfig::S3 { bucket, .. } => bucket.clone(),
        ServerConfig::GoogleDrive { account_email, .. } => account_email.clone(),
    }
}

fn with_user(host: &str, user: &str, anonymous: bool) -> String {
    if anonymous || user.is_empty() {
        return host.to_owned();
    }
    format!("{user}@{host}")
}

fn state_word(state: &ConnectionState) -> &'static str {
    match state {
        ConnectionState::Live => t("servers.state.connected"),
        ConnectionState::Connecting => t("servers.state.connecting"),
        ConnectionState::Lost(_) => t("servers.state.lost"),
        ConnectionState::Disconnected => t("servers.state.disconnected"),
    }
}

/// Status bar text: "SFTP · designer@studio.example" while live, otherwise protocol, state and the listing's age.
pub fn status_text(
    kind: ProviderKind,
    identity: &str,
    state: &ConnectionState,
    listing_age: Option<Duration>,
) -> String {
    let protocol = provider_label(kind).to_owned();
    if *state == ConnectionState::Live {
        return [protocol, identity.to_owned()].join(" · ");
    }
    let age = listing_age.map(|age| tr("servers.status.listing_age", &[("age", &format_age(age))]));
    let parts = [Some(protocol), Some(state_word(state).to_owned()), age];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionBanner {
    pub server: ServerId,
    pub message: String,
    pub note: String,
    /// What "Details" copies.
    pub diagnostics: String,
}

pub struct BannerInput<'a> {
    pub name: &'a str,
    pub location: &'a RemoteLocation,
    pub state: &'a ConnectionState,
    /// Age of the listing the tab still shows.
    pub listing_age: Option<Duration>,
}

/// The banner of a tab whose connection is lost or was never made in this session; `None` while it is live or connecting.
pub fn connection_banner(input: &BannerInput<'_>) -> Option<ConnectionBanner> {
    let (message, reason) = match input.state {
        ConnectionState::Lost(reason) => (
            tr("banner.lost", &[("name", input.name)]),
            Some(reason.as_str()),
        ),
        ConnectionState::Disconnected => (tr("banner.disconnected", &[("name", input.name)]), None),
        ConnectionState::Live | ConnectionState::Connecting => return None,
    };
    let age = input
        .listing_age
        .map(|age| tr("banner.note_age", &[("age", &format_age(age))]));
    let note = [age.as_deref(), reason]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    Some(ConnectionBanner {
        server: input.location.server.clone(),
        message,
        note,
        diagnostics: diagnostics(input, reason),
    })
}

fn diagnostics(input: &BannerInput<'_>, reason: Option<&str>) -> String {
    let lines = [
        format!("server: {} ({})", input.name, input.location.server),
        format!("protocol: {}", provider_label(input.location.kind)),
        format!("location: {}", input.location),
        format!("state: {:?}", input.state),
        format!("reason: {}", reason.unwrap_or("none")),
        format!("fx: {}", env!("CARGO_PKG_VERSION")),
    ];
    lines.join("\n")
}
