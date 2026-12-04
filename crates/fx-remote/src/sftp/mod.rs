//! SSH/SFTP provider: the system `ssh` carries the session, so `~/.ssh/config`, the agent and `ProxyJump` just work.

mod target;
mod terminal;

#[cfg(unix)]
mod blocking;
#[cfg(unix)]
mod connect;
#[cfg(unix)]
mod error;
#[cfg(unix)]
mod fs;
#[cfg(unix)]
mod listing;
#[cfg(unix)]
mod ops;
#[cfg(unix)]
mod read;
#[cfg(unix)]
mod write;

#[cfg(not(unix))]
pub(crate) use crate::connector::unavailable as connect;
#[cfg(unix)]
pub(crate) use connect::connect;
pub use terminal::ssh_terminal_command;
