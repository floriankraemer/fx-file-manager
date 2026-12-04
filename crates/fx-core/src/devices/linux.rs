use super::{
    Device, DeviceAction, DeviceError, DeviceKind, gvfs, mountinfo, root_device, run_tool, udisks,
};
use std::fs;
use std::path::Path;

pub(super) fn discover() -> Vec<Device> {
    let mut found = vec![root_device()];
    match fs::read_to_string("/proc/self/mountinfo") {
        Ok(text) => found.extend(mountinfo::devices_from(&text, sysfs_removable)),
        Err(err) => log::warn!("cannot read the mount table: {err}"),
    }
    found.extend(gvfs::discover(&gvfs::root()));
    found
}

/// Network and WSL mounts have no disk behind them for the disk service to resolve.
fn is_block_node(source: &str) -> bool {
    source.starts_with("/dev/")
}

fn unmount_mount_point(device: &Device) -> Result<(), DeviceError> {
    let mount_point = device.path.to_string_lossy();
    run_tool("umount", &[&mount_point])
}

/// USB sticks and cards mounted by hand are flagged by the kernel, whatever their mount point.
fn sysfs_removable(source: &str) -> bool {
    let Some(node) = source.strip_prefix("/dev/") else {
        return false;
    };
    let class = Path::new("/sys/class/block").join(node);
    // A partition has no flag of its own; its parent disk does.
    [class.join("removable"), class.join("../removable")]
        .iter()
        .any(|flag| fs::read_to_string(flag).is_ok_and(|value| value.trim() == "1"))
}

pub(super) fn run(device: &Device, action: DeviceAction) -> Result<(), DeviceError> {
    match (device.kind, action) {
        (DeviceKind::Gvfs, DeviceAction::Unmount) => gvfs::unmount(device),
        (DeviceKind::Gvfs, DeviceAction::Reconnect) => gvfs::reconnect(device),
        (_, DeviceAction::Unmount) if is_block_node(&device.source) => {
            udisks::unmount(&device.source)
        }
        (_, DeviceAction::Unmount) => unmount_mount_point(device),
        (_, DeviceAction::Eject) => udisks::eject(&device.source),
        _ => Err(DeviceError::new("this device does not offer that")),
    }
}
