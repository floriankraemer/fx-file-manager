//! Saved servers, their connections and the Connect dialog's data. No UI.

mod book;
mod connection;
mod ssh_config;
mod suggest;

pub use book::{RECENT_SERVERS_MAX, RecentServer, ServerBook};
pub(crate) use connection::{ConnectionManager, KeychainDialer};
pub use connection::{ConnectionState, Dialer};
pub use ssh_config::{parse_ssh_config_hosts, read_ssh_config_hosts};
pub use suggest::{ConnectRow, ConnectRowKind, ConnectTarget, connect_rows};
