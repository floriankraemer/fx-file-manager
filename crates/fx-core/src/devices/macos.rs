use super::{Device, DeviceAction, DeviceError, DeviceKind, root_device, run_tool};
use std::ffi::CStr;
use std::path::{Path, PathBuf};

const VOLUMES: &str = "/Volumes";

struct Mount {
    path: PathBuf,
    fstype: String,
    source: String,
    local: bool,
}

pub(super) fn discover() -> Vec<Device> {
    let mut found = vec![root_device()];
    found.extend(mounts().into_iter().filter_map(device));
    found
}

/// `getmntinfo` hands out a buffer it owns and reuses, so only one probe may run at a time; the sidebar guarantees that.
fn mounts() -> Vec<Mount> {
    let mut table: *mut libc::statfs = std::ptr::null_mut();
    // SAFETY: `table` receives a pointer to `count` initialised entries owned by libc, which stay valid until the next call.
    let count = unsafe { libc::getmntinfo(&mut table, libc::MNT_NOWAIT) };
    if count <= 0 || table.is_null() {
        return Vec::new();
    }
    // SAFETY: see above; the slice is copied into owned values before returning.
    let entries = unsafe { std::slice::from_raw_parts(table, count as usize) };
    entries.iter().map(mount).collect()
}

fn mount(entry: &libc::statfs) -> Mount {
    let text = |chars: &[libc::c_char]| {
        // SAFETY: the kernel NUL-terminates these fixed-size name fields.
        unsafe { CStr::from_ptr(chars.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    };
    Mount {
        path: PathBuf::from(text(&entry.f_mntonname)),
        fstype: text(&entry.f_fstypename),
        source: text(&entry.f_mntfromname),
        local: entry.f_flags & libc::MNT_LOCAL as u32 != 0,
    }
}

fn device(mount: Mount) -> Option<Device> {
    let kind = volume_kind(&mount.path, mount.local, &mount.fstype)?;
    let label = mount.path.file_name()?.to_string_lossy().into_owned();
    Some(Device {
        path: mount.path,
        label,
        kind,
        source: mount.source,
        offline: false,
    })
}

/// Only mounts directly below `/Volumes` are listed; the system volumes live elsewhere.
pub(super) fn volume_kind(path: &Path, local: bool, fstype: &str) -> Option<DeviceKind> {
    let below = path.strip_prefix(VOLUMES).ok()?;
    if below.components().count() != 1 {
        return None;
    }
    Some(match (local, fstype) {
        (false, _) => DeviceKind::Network,
        (true, "cd9660" | "udf") => DeviceKind::Optical,
        (true, _) => DeviceKind::Removable,
    })
}

pub(super) fn run(device: &Device, action: DeviceAction) -> Result<(), DeviceError> {
    let path = device.path.to_string_lossy();
    match (device.kind, action) {
        (DeviceKind::Network, DeviceAction::Unmount) => run_tool("umount", &[&path]),
        (_, DeviceAction::Unmount) => run_tool("diskutil", &["unmount", &path]),
        (_, DeviceAction::Eject) => run_tool("diskutil", &["eject", &path]),
        _ => Err(DeviceError::new("this device does not offer that")),
    }
}
