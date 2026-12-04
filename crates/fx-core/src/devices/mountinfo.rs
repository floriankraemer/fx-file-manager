//! `/proc/self/mountinfo` turned into the mounts worth a sidebar entry.

use super::{Device, DeviceKind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Mount {
    /// `major:minor`, shared by every mount of one file system, bind mounts included.
    pub dev: String,
    /// The part of the file system that is mounted; `/` unless it is a bind mount or a subvolume.
    pub root: String,
    pub mount_point: PathBuf,
    pub fstype: String,
    pub source: String,
}

/// Parent directories of mounts the system manages; none of them is something a user opens.
const SYSTEM_DIRS: [&str; 12] = [
    "/boot",
    "/efi",
    "/sys",
    "/proc",
    "/dev",
    "/snap",
    "/var/lib",
    "/var/snap",
    "/var/log",
    "/etc",
    "/usr",
    "/run",
];
/// Where desktops mount removable media.
const MEDIA_DIRS: [&str; 2] = ["/media", "/run/media"];
const NETWORK_FS: [&str; 6] = ["nfs", "nfs4", "cifs", "smb3", "fuse.sshfs", "ceph"];
/// WSL shows Windows drives as `/mnt/c` through these.
const WSL_DRIVE_FS: [&str; 2] = ["9p", "drvfs"];

pub(super) fn parse(text: &str) -> Vec<Mount> {
    text.lines().filter_map(parse_line).collect()
}

/// `36 35 98:0 /root /mnt rw,noatime master:1 - ext3 /dev/root rw`: fixed fields, optional fields, a `-`, then the file system.
fn parse_line(line: &str) -> Option<Mount> {
    let (head, tail) = line.split_once(" - ")?;
    let mut head = head.split(' ');
    let (dev, root, mount_point) = (head.nth(2)?, head.next()?, head.next()?);
    let mut tail = tail.split(' ');
    Some(Mount {
        dev: dev.to_owned(),
        root: unescape(root),
        mount_point: PathBuf::from(unescape(mount_point)),
        fstype: tail.next()?.to_owned(),
        source: unescape(tail.next()?),
    })
}

/// The kernel writes space, tab, newline and backslash as `\ooo` octal.
fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let octal = bytes.get(i + 1..i + 4).and_then(octal_byte);
        match (bytes[i], octal) {
            (b'\\', Some(byte)) => {
                out.push(byte);
                i += 4;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn octal_byte(digits: &[u8]) -> Option<u8> {
    let value = digits.iter().try_fold(0u32, |acc, &d| {
        char::from(d).to_digit(8).map(|digit| acc * 8 + digit)
    })?;
    u8::try_from(value).ok()
}

#[cfg(test)]
mod tests;

fn is_block_source(mount: &Mount) -> bool {
    let node = mount.source.starts_with("/dev/");
    let virtual_node = ["/dev/loop", "/dev/ram", "/dev/zram"]
        .iter()
        .any(|prefix| mount.source.starts_with(prefix));
    node && !virtual_node && mount.fstype != "squashfs"
}

fn hidden(path: &Path) -> bool {
    let system = SYSTEM_DIRS.iter().any(|dir| path.starts_with(dir));
    let media = MEDIA_DIRS.iter().any(|dir| path.starts_with(dir));
    path.parent().is_none() || (system && !media)
}

/// What a mount is, or `None` when it is not a device a user would look for.
pub(super) fn classify(mount: &Mount) -> Option<DeviceKind> {
    if hidden(&mount.mount_point) {
        return None;
    }
    let media = MEDIA_DIRS
        .iter()
        .any(|dir| mount.mount_point.starts_with(dir));
    let fstype = mount.fstype.as_str();
    if NETWORK_FS.contains(&fstype) {
        return Some(DeviceKind::Network);
    }
    if WSL_DRIVE_FS.contains(&fstype) && mount.mount_point.starts_with("/mnt") {
        return Some(DeviceKind::Fixed);
    }
    if !is_block_source(mount) {
        return None;
    }
    Some(match fstype {
        "iso9660" | "udf" => DeviceKind::Optical,
        _ if media => DeviceKind::Removable,
        _ => DeviceKind::Fixed,
    })
}

/// The device mounts of `mounts`: pseudo and system mounts are dropped, and so is every extra mount of a
/// file system that is already listed (bind mounts, btrfs subvolumes), the root file system included.
pub(super) fn select(mounts: Vec<Mount>) -> Vec<(Mount, DeviceKind)> {
    let root_dev = mounts
        .iter()
        .find(|m| m.mount_point == Path::new("/"))
        .map(|m| m.dev.clone());
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<(Mount, DeviceKind)> = Vec::new();
    for mount in mounts {
        let Some(kind) = classify(&mount) else {
            continue;
        };
        if root_dev.as_ref() == Some(&mount.dev) {
            continue;
        }
        match seen.get(&mount.dev) {
            Some(&i) if out[i].0.root != "/" && mount.root == "/" => out[i] = (mount, kind),
            Some(_) => {}
            None => {
                seen.insert(mount.dev.clone(), out.len());
                out.push((mount, kind));
            }
        }
    }
    out
}

/// Removable media is named by its volume label, which is the last part of the mount point.
pub(super) fn device(mount: Mount, kind: DeviceKind) -> Device {
    let named = matches!(kind, DeviceKind::Removable | DeviceKind::Optical);
    let label = match mount.mount_point.file_name() {
        Some(name) if named => name.to_string_lossy().into_owned(),
        _ => mount.mount_point.to_string_lossy().into_owned(),
    };
    Device {
        path: mount.mount_point,
        label,
        kind,
        source: mount.source,
        offline: false,
    }
}

/// `removable` tells from the block device node whether the kernel flags it removable (USB sticks mounted under `/mnt`).
pub(super) fn devices_from(text: &str, removable: impl Fn(&str) -> bool) -> Vec<Device> {
    select(parse(text))
        .into_iter()
        .map(|(mount, kind)| {
            let upgrade = kind == DeviceKind::Fixed && removable(&mount.source);
            device(mount, if upgrade { DeviceKind::Removable } else { kind })
        })
        .collect()
}
