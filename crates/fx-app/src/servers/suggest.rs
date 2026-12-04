//! Rows of the Connect dialog's "Open a server" search, as plain data.

use super::book::ServerBook;
use fx_core::ServerId;
use fx_remote::{Pasted, ServerConfig, ServerDraft, parse_pasted, parse_user_at_host};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectRowKind {
    Recent,
    Saved,
    SshHost,
    /// `user@host` typed directly.
    Direct,
    /// A pasted URL or share path.
    Url,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectTarget {
    /// Open a saved server.
    Server(ServerId),
    /// Open the New connection form prefilled with this server.
    Draft(ServerDraft),
    /// Open the local UNC path of an SMB share.
    NetworkShare(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectRow {
    pub kind: ConnectRowKind,
    pub title: String,
    /// Where the row leads, e.g. `sftp://prod/srv/app` or the typed host; not translated.
    pub detail: String,
    pub target: ConnectTarget,
}

/// Rows for `query`. Empty: recents, then the other saved servers. Otherwise a pasted URL or
/// `user@host` first, then the recents, saved servers and SSH hosts that contain the query.
pub fn connect_rows(query: &str, book: &ServerBook, ssh_hosts: &[String]) -> Vec<ConnectRow> {
    let query = query.trim();
    let mut rows = typed_rows(query);
    rows.extend(recent_rows(query, book));
    rows.extend(saved_rows(query, book));
    rows.extend(ssh_rows(query, book, ssh_hosts));
    rows
}

fn typed_rows(query: &str) -> Vec<ConnectRow> {
    if let Some(pasted) = parse_pasted(query) {
        return vec![pasted_row(pasted, query)];
    }
    parse_user_at_host(query)
        .map(|draft| ConnectRow {
            kind: ConnectRowKind::Direct,
            title: query.to_owned(),
            detail: query.to_owned(),
            target: ConnectTarget::Draft(draft),
        })
        .into_iter()
        .collect()
}

fn pasted_row(pasted: Pasted, query: &str) -> ConnectRow {
    let (title, target) = match pasted {
        Pasted::Server(draft) => (draft.name.clone(), ConnectTarget::Draft(draft)),
        Pasted::NetworkShare(share) => (share.clone(), ConnectTarget::NetworkShare(share)),
    };
    ConnectRow {
        kind: ConnectRowKind::Url,
        title,
        detail: query.to_owned(),
        target,
    }
}

fn matches(query: &str, haystacks: &[&str]) -> bool {
    let query = query.to_lowercase();
    query.is_empty() || haystacks.iter().any(|h| h.to_lowercase().contains(&query))
}

fn recent_rows(query: &str, book: &ServerBook) -> Vec<ConnectRow> {
    book.recent
        .iter()
        .filter_map(|recent| {
            let profile = book.profile(&recent.server)?;
            matches(query, &[&profile.name, recent.server.as_str()]).then(|| ConnectRow {
                kind: ConnectRowKind::Recent,
                title: profile.name.clone(),
                detail: format!(
                    "{}://{}{}",
                    profile.kind().scheme(),
                    profile.id,
                    recent.folder
                ),
                target: ConnectTarget::Server(profile.id.clone()),
            })
        })
        .collect()
}

fn saved_rows(query: &str, book: &ServerBook) -> Vec<ConnectRow> {
    let is_recent = |id: &ServerId| book.recent.iter().any(|recent| recent.server == *id);
    book.servers
        .iter()
        .filter(|profile| !is_recent(&profile.id))
        .filter(|profile| matches(query, &[&profile.name, profile.id.as_str()]))
        .map(|profile| ConnectRow {
            kind: ConnectRowKind::Saved,
            title: profile.name.clone(),
            detail: format!(
                "{}://{}{}",
                profile.kind().scheme(),
                profile.id,
                profile.starting_folder
            ),
            target: ConnectTarget::Server(profile.id.clone()),
        })
        .collect()
}

/// Hosts a saved SSH server already uses are not offered twice.
fn ssh_rows(query: &str, book: &ServerBook, ssh_hosts: &[String]) -> Vec<ConnectRow> {
    let saved = |host: &str| {
        book.servers.iter().any(|profile| {
            matches!(&profile.config, ServerConfig::Ssh { host_or_alias, .. } if host_or_alias == host)
        })
    };
    ssh_hosts
        .iter()
        .filter(|host| !saved(host) && matches(query, &[host]))
        .map(|host| ConnectRow {
            kind: ConnectRowKind::SshHost,
            title: host.clone(),
            detail: format!("ssh {host}"),
            target: ConnectTarget::Draft(ServerDraft {
                name: host.clone(),
                config: ServerConfig::Ssh {
                    host_or_alias: host.clone(),
                    port: None,
                },
                starting_folder: fx_core::RemotePath::root(),
            }),
        })
        .collect()
}
