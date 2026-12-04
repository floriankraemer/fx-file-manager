//! `servers.toml`: the saved profiles and the recently opened servers. Holds no secrets.

use crate::settings::{config_dir, quarantine_corrupt, write_atomic};
use fx_core::{RemotePath, ServerId};
use fx_remote::ServerProfile;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Recent servers kept, whatever their type.
pub const RECENT_SERVERS_MAX: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentServer {
    pub server: ServerId,
    /// Where the server was last browsed, for reopening there.
    pub folder: RemotePath,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerBook {
    #[serde(rename = "server", skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<ServerProfile>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent: Vec<RecentServer>,
}

impl ServerBook {
    /// `<config dir>/fx/servers.toml`, next to `settings.toml`.
    pub fn path() -> Option<PathBuf> {
        config_dir().map(|dir| dir.join("fx").join("servers.toml"))
    }

    /// A missing or unreadable file gives an empty book; a corrupt one is moved to `servers.toml.corrupt` first.
    pub fn load_from(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|err| {
                quarantine_corrupt(path, &err);
                Self::default()
            }),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                log::warn!("cannot read servers {}: {err}", path.display());
                Self::default()
            }
        }
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(io::Error::other)?;
        write_atomic(path, &text)
    }

    pub fn profile(&self, id: &ServerId) -> Option<&ServerProfile> {
        self.servers.iter().find(|profile| profile.id == *id)
    }

    /// Replaces the profile with the same id, or appends a new one.
    pub fn upsert(&mut self, profile: ServerProfile) {
        match self.servers.iter_mut().find(|known| known.id == profile.id) {
            Some(known) => *known = profile,
            None => self.servers.push(profile),
        }
    }

    /// Removes the profile and its recents.
    pub fn remove(&mut self, id: &ServerId) -> Option<ServerProfile> {
        self.recent.retain(|recent| recent.server != *id);
        let at = self.servers.iter().position(|profile| profile.id == *id)?;
        Some(self.servers.remove(at))
    }

    /// Moves `server` to the front of the recents with its folder. False if nothing changed.
    pub fn remember(&mut self, server: &ServerId, folder: &RemotePath) -> bool {
        let known = self.recent.first();
        if known.is_some_and(|recent| recent.server == *server && recent.folder == *folder) {
            return false;
        }
        self.recent.retain(|recent| recent.server != *server);
        self.recent.insert(
            0,
            RecentServer {
                server: server.clone(),
                folder: folder.clone(),
            },
        );
        self.recent.truncate(RECENT_SERVERS_MAX);
        true
    }

    pub fn forget_recent(&mut self, server: &ServerId) -> bool {
        let before = self.recent.len();
        self.recent.retain(|recent| recent.server != *server);
        self.recent.len() != before
    }

    pub fn last_folder(&self, server: &ServerId) -> Option<&RemotePath> {
        let recent = self.recent.iter().find(|recent| recent.server == *server);
        recent.map(|recent| &recent.folder)
    }

    /// A free id derived from `name`: lowercase letters and digits joined by `-`, numbered on a clash.
    pub fn unique_id(&self, name: &str) -> ServerId {
        let slug = slugify(name);
        let taken = |candidate: &str| self.servers.iter().any(|p| p.id.as_str() == candidate);
        let mut candidate = slug.clone();
        let mut number = 2;
        while taken(&candidate) {
            candidate = format!("{slug}-{number}");
            number += 1;
        }
        ServerId::new(&candidate).expect("a slug holds only characters a server id allows")
    }
}

fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars().map(|c| c.to_ascii_lowercase()) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() { "server" } else { slug }.to_owned()
}
