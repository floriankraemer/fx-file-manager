//! GVfs mounts: the shared backend of GNOME and KDE file managers exposes each mount as a folder under
//! `$XDG_RUNTIME_DIR/gvfs`, named `scheme:key=value,key=value`.

use super::{Device, DeviceError, DeviceKind, percent_decode, run_tool};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

struct Entry {
    scheme: String,
    params: Vec<(String, String)>,
}

impl Entry {
    fn parse(name: &str) -> Option<Self> {
        let (scheme, rest) = name.split_once(':')?;
        let params = rest
            .split(',')
            .filter_map(|pair| pair.split_once('='))
            .map(|(key, value)| (key.to_owned(), percent_decode(value)))
            .collect();
        Some(Self {
            scheme: scheme.to_owned(),
            params,
        })
    }

    fn param(&self, key: &str) -> Option<&str> {
        let (_, value) = self.params.iter().find(|(k, _)| k == key)?;
        Some(value.as_str())
    }
}

#[cfg(test)]
mod tests;

/// The folder GVfs mounts appear in.
pub(super) fn root() -> PathBuf {
    root_in(std::env::var_os("XDG_RUNTIME_DIR"))
}

fn root_in(runtime_dir: Option<OsString>) -> PathBuf {
    match runtime_dir {
        Some(runtime) if !runtime.is_empty() => PathBuf::from(runtime).join("gvfs"),
        _ => PathBuf::from(format!(
            "/run/user/{}/gvfs",
            rustix::process::getuid().as_raw()
        )),
    }
}

/// Lists the mounts without opening any of them: a phone that went to sleep would stall a `stat`.
pub(super) fn discover(root: &Path) -> Vec<Device> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            Some(Device {
                label: label(&name)?,
                path: entry.path(),
                kind: DeviceKind::Gvfs,
                source: name,
                offline: false,
            })
        })
        .collect()
}

/// `smb-share:server=nas,share=media` reads "media on nas"; most others are named after their host.
pub(super) fn label(name: &str) -> Option<String> {
    let entry = Entry::parse(name)?;
    if let (Some(server), Some(share)) = (entry.param("server"), entry.param("share")) {
        return Some(format!("{share} on {server}"));
    }
    Some(entry.param("host").unwrap_or(name).to_owned())
}

/// The address to hand `gio mount`, e.g. `sftp://me@host/`.
pub(super) fn uri(name: &str) -> Option<String> {
    let entry = Entry::parse(name)?;
    if let (Some(server), Some(share)) = (entry.param("server"), entry.param("share")) {
        return Some(format!("smb://{server}/{share}"));
    }
    let host = entry.param("host")?;
    let user = entry.param("user").map(|user| format!("{user}@"));
    let port = entry.param("port").map(|port| format!(":{port}"));
    let scheme = entry.scheme.as_str();
    Some(format!(
        "{scheme}://{}{host}{}/",
        user.unwrap_or_default(),
        port.unwrap_or_default()
    ))
}

pub(super) fn unmount(device: &Device) -> Result<(), DeviceError> {
    run_tool("gio", &["mount", "-u", &address(device)?])
}

/// Opening the address again makes the backend mount it afresh; a mount that hung is replaced.
pub(super) fn reconnect(device: &Device) -> Result<(), DeviceError> {
    run_tool("gio", &["mount", &address(device)?])
}

fn address(device: &Device) -> Result<String, DeviceError> {
    uri(&device.source)
        .ok_or_else(|| DeviceError::new(format!("{} has no address to mount", device.label)))
}
