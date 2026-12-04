//! Saved servers, their connections and the Connect dialog's data. No UI.

mod banner;
mod book;
mod connection;
mod delete;
mod draft;
mod entries;
mod impact;
mod menu;
mod path_bar;
mod signin;
mod ssh_config;
mod suggest;
mod terminal;

#[cfg(test)]
mod banner_tests;
#[cfg(test)]
mod book_tests;
#[cfg(test)]
mod connection_tests;
#[cfg(test)]
mod draft_tests;
#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod suggest_tests;
#[cfg(test)]
mod views_tests;

pub use banner::{
    BannerInput, ConnectionBanner, connection_banner, format_age, profile_identity, provider_label,
    status_text,
};
pub use book::{RECENT_SERVERS_MAX, RecentServer, ServerBook};
pub(crate) use connection::{ConnectionManager, KeychainDialer};
pub use connection::{ConnectionState, Dialer};
pub use delete::{RemoteDeletePrompt, remote_delete_prompt};
pub use draft::{
    DraftError, DraftWarning, FormDraft, FormKind, S3Fields, ServerIcon, color_from_name,
    color_name, s3_fields,
};
pub use entries::{Liveness, ServerEntry, ServerRoot, server_entries};
pub use impact::{DisconnectImpact, TransferImpact, disconnect_impact};
pub use menu::{ServerAction, ServerMenuContext, ServerMenuEntry, server_menu};
pub use path_bar::{Crumb, MachineChip, remote_breadcrumbs};
pub use signin::{DriveSignIn, SignInResult};
pub(crate) use signin::{SignIns, sign_out};
pub use ssh_config::{parse_ssh_config_hosts, read_ssh_config_hosts};
pub use suggest::{ConnectRow, ConnectRowKind, ConnectTarget, connect_rows};
pub use terminal::{TerminalOs, launch_terminal, on_path, terminal_launch};
