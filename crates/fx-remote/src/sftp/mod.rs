//! SSH/SFTP provider: the system `ssh` carries the session, so `~/.ssh/config`, the agent and `ProxyJump` just work.

mod target;
mod terminal;

mod connect;
mod error;
mod fs;
mod listing;
mod ops;
mod process;
mod read;
mod write;

#[cfg(test)]
mod stub_tests;

pub(crate) use connect::connect;
pub use terminal::ssh_terminal_command;
