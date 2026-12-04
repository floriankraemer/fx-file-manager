//! Devices behind the sidebar: local and removable volumes, optical drives, network mounts and phones,
//! with the action the OS offers to take each one away.

#[cfg(target_os = "linux")]
mod gvfs;
#[cfg(target_os = "linux")]
mod mountinfo;
mod smb;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod udisks;
#[cfg(target_os = "linux")]
use linux as platform;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod platform {
    use super::{Device, DeviceAction, DeviceError};

    pub(super) fn discover() -> Vec<Device> {
        vec![super::root_device()]
    }

    pub(super) fn run(_device: &Device, _action: DeviceAction) -> Result<(), DeviceError> {
        Err(DeviceError::new("this system offers no way to do that"))
    }
}

pub use smb::{ShareError, normalize_share};
#[cfg(windows)]
pub use windows::{NetworkFolder, connect_network_folder, free_drive_letters};

use std::fmt;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    Fixed,
    Removable,
    Optical,
    /// A mapped drive or a network file system mounted by the OS.
    Network,
    /// A mount of the GVfs shared backend: phones, cameras, SFTP and SMB folders opened by a file manager.
    Gvfs,
    /// A phone or camera of the Windows shell namespace; its path is a `wpd://` URL, see [`crate::portable`].
    Portable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceAction {
    SafelyRemove,
    Eject,
    Unmount,
    Disconnect,
    Reconnect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub path: PathBuf,
    pub label: String,
    pub kind: DeviceKind,
    /// What the OS knows the device by: the block device node, the UNC path of a mapped drive or the GVfs entry name.
    pub source: String,
    /// A remembered network drive that is not connected right now.
    pub offline: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Os {
    Linux,
    Mac,
    Windows,
}

impl Os {
    fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Linux
        }
    }
}

impl Device {
    /// The actions the OS offers for this device, the main one first. Empty for a drive that cannot be taken away.
    pub fn actions(&self) -> Vec<DeviceAction> {
        actions_for(
            self.kind,
            self.offline,
            self.is_system_root(),
            Os::current(),
        )
    }

    /// The action behind the inline eject button of a removable device.
    pub fn eject_action(&self) -> Option<DeviceAction> {
        let removable = matches!(self.kind, DeviceKind::Removable | DeviceKind::Optical);
        removable.then(|| self.actions().first().copied()).flatten()
    }

    fn is_system_root(&self) -> bool {
        self.path.parent().is_none()
    }
}

fn actions_for(kind: DeviceKind, offline: bool, system_root: bool, os: Os) -> Vec<DeviceAction> {
    use DeviceAction::{Disconnect, Eject, Reconnect, SafelyRemove, Unmount};
    match (kind, os) {
        (DeviceKind::Removable, Os::Windows) => vec![SafelyRemove],
        (DeviceKind::Removable | DeviceKind::Optical, _) => vec![Eject],
        (DeviceKind::Fixed, Os::Linux) if !system_root => vec![Unmount],
        (DeviceKind::Fixed, _) => Vec::new(),
        (DeviceKind::Network, Os::Windows) if offline => vec![Reconnect, Disconnect],
        (DeviceKind::Network, Os::Windows) => vec![Disconnect],
        (DeviceKind::Network, _) => vec![Unmount],
        (DeviceKind::Gvfs, _) => vec![Unmount, Reconnect],
        (DeviceKind::Portable, _) => Vec::new(),
    }
}

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceError(String);

impl DeviceError {
    pub(crate) fn new(reason: impl Into<String>) -> Self {
        Self(reason.into())
    }

    /// The reason the OS gave, without technical suffixes.
    pub fn reason(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DeviceError {}

impl From<std::io::Error> for DeviceError {
    fn from(err: std::io::Error) -> Self {
        Self::new(strip_os_error(&err.to_string()))
    }
}

/// `io::Error` appends " (os error N)", which tells a user nothing.
pub(crate) fn strip_os_error(text: &str) -> String {
    text.split(" (os error ").next().unwrap_or(text).to_owned()
}

/// Lists the devices that are there now: the filesystem root first, then the rest by label.
/// Probes the OS and can block on a dead mount, so call it off the UI thread.
pub fn discover() -> Vec<Device> {
    let mut found = platform::discover();
    let keep_first = usize::from(found.first().is_some_and(Device::is_system_root));
    found[keep_first..].sort_by(|a, b| a.label.cmp(&b.label));
    found
}

/// Phones and cameras of the Windows shell namespace, which can block for long: list them apart from [`discover`].
pub fn discover_portable() -> Vec<Device> {
    #[cfg(windows)]
    return windows::portable_devices();
    #[cfg(not(windows))]
    Vec::new()
}

/// Runs `action` on `device`. Blocks until the OS answers, so call it off the UI thread.
pub fn run(device: &Device, action: DeviceAction) -> Result<(), DeviceError> {
    platform::run(device, action)
}

#[cfg(not(windows))]
fn root_device() -> Device {
    Device {
        path: PathBuf::from("/"),
        label: "/".to_owned(),
        kind: DeviceKind::Fixed,
        source: "/".to_owned(),
        offline: false,
    }
}

/// Runs a system tool and turns its failure into the reason it printed.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn run_tool(program: &str, args: &[&str]) -> Result<(), DeviceError> {
    let program = crate::system_program(program)?;
    let output = std::process::Command::new(program).args(args).output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(DeviceError::new(tool_failure(&output)))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn tool_failure(output: &std::process::Output) -> String {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    let message = [text(&output.stderr), text(&output.stdout)]
        .into_iter()
        .find(|t| !t.is_empty());
    message.unwrap_or_else(|| output.status.to_string())
}

/// Decodes `%XX` escapes; a stray `%` stays as it is.
pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = bytes.get(i + 1..i + 3).and_then(hex_byte);
        match (bytes[i], escaped) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_byte(pair: &[u8]) -> Option<u8> {
    let digit = |b: u8| char::from(b).to_digit(16);
    let (high, low) = (digit(pair[0])?, digit(pair[1])?);
    u8::try_from(high * 16 + low).ok()
}
