//! Saved servers, their connections and the Connect dialog's data. No UI.

mod banner;
mod book;
mod connection;
mod delete;
mod entries;
mod impact;
mod menu;
mod path_bar;
mod ssh_config;
mod suggest;
mod terminal;

pub use banner::{
    BannerInput, ConnectionBanner, connection_banner, format_age, profile_identity, provider_label,
    status_text,
};
pub use book::{RECENT_SERVERS_MAX, RecentServer, ServerBook};
pub(crate) use connection::{ConnectionManager, KeychainDialer};
pub use connection::{ConnectionState, Dialer};
pub use delete::{RemoteDeletePrompt, remote_delete_prompt};
pub use entries::{Liveness, ServerEntry, ServerRoot, server_entries};
pub use impact::{DisconnectImpact, TransferImpact, disconnect_impact};
pub use menu::{ServerAction, ServerMenuContext, ServerMenuEntry, server_menu};
pub use path_bar::{Crumb, MachineChip, remote_breadcrumbs};
pub use ssh_config::{parse_ssh_config_hosts, read_ssh_config_hosts};
pub use suggest::{ConnectRow, ConnectRowKind, ConnectTarget, connect_rows};
pub use terminal::{TerminalOs, launch_terminal, on_path, terminal_launch};
