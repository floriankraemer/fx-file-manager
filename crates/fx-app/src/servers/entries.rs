//! The sidebar's Servers group: saved servers, then unsaved ones that are still connected.

use super::ConnectionState;
use crate::t;
use fx_core::{ProviderKind, RemoteLocation, RemotePath, ServerId};
use fx_remote::{ServerConfig, ServerProfile};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Liveness {
    Idle,
    Connecting,
    Live,
    Lost,
}

impl From<&ConnectionState> for Liveness {
    fn from(state: &ConnectionState) -> Self {
        match state {
            ConnectionState::Disconnected => Self::Idle,
            ConnectionState::Connecting => Self::Connecting,
            ConnectionState::Live => Self::Live,
            ConnectionState::Lost(_) => Self::Lost,
        }
    }
}

/// A folder a server entry expands into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerRoot {
    pub label: &'static str,
    pub location: RemoteLocation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEntry {
    pub id: ServerId,
    pub name: String,
    pub kind: ProviderKind,
    /// A name from the UI's colour palette.
    pub color: Option<String>,
    pub icon: Option<String>,
    pub saved: bool,
    pub liveness: Liveness,
    /// Google Drive accounts list their three roots below the account; other servers have none.
    pub roots: Vec<ServerRoot>,
}

/// Saved servers in saved order, then the unsaved `session` servers that are not disconnected.
pub fn server_entries(
    saved: &[ServerProfile],
    session: &[ServerProfile],
    state: impl Fn(&ServerId) -> ConnectionState,
) -> Vec<ServerEntry> {
    let kept = session
        .iter()
        .filter(|profile| state(&profile.id) != ConnectionState::Disconnected);
    let all = saved
        .iter()
        .map(|profile| (profile, true))
        .chain(kept.map(|profile| (profile, false)));
    all.map(|(profile, is_saved)| entry(profile, is_saved, Liveness::from(&state(&profile.id))))
        .collect()
}

fn entry(profile: &ServerProfile, saved: bool, liveness: Liveness) -> ServerEntry {
    ServerEntry {
        id: profile.id.clone(),
        name: profile.name.clone(),
        kind: profile.kind(),
        color: profile.color.clone(),
        icon: profile.icon.clone(),
        saved,
        liveness,
        roots: drive_roots(profile),
    }
}

fn drive_roots(profile: &ServerProfile) -> Vec<ServerRoot> {
    if !matches!(profile.config, ServerConfig::GoogleDrive { .. }) {
        return Vec::new();
    }
    [
        (t("servers.drive.my_drive"), "/My Drive"),
        (t("servers.drive.shared_drives"), "/Shared drives"),
        (t("servers.drive.shared_with_me"), "/Shared with me"),
    ]
    .into_iter()
    .filter_map(|(label, path)| {
        Some(ServerRoot {
            label,
            location: RemoteLocation {
                kind: profile.kind(),
                server: profile.id.clone(),
                path: RemotePath::new(path).ok()?,
            },
        })
    })
    .collect()
}
