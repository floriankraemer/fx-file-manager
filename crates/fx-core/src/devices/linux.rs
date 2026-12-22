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

/// Who carries out an action.
#[derive(Debug, PartialEq, Eq)]
enum Route {
    GvfsUnmount,
    GvfsReconnect,
    DiskUnmount,
    DiskEject,
    ToolUnmount,
    Unsupported,
}

fn route(device: &Device, action: DeviceAction) -> Route {
    match (device.kind, action) {
        (DeviceKind::Gvfs, DeviceAction::Unmount) => Route::GvfsUnmount,
        (DeviceKind::Gvfs, DeviceAction::Reconnect) => Route::GvfsReconnect,
        (_, DeviceAction::Unmount) if is_block_node(&device.source) => Route::DiskUnmount,
        (_, DeviceAction::Unmount) => Route::ToolUnmount,
        (_, DeviceAction::Eject) => Route::DiskEject,
        _ => Route::Unsupported,
    }
}

pub(super) fn run(device: &Device, action: DeviceAction) -> Result<(), DeviceError> {
    match route(device, action) {
        Route::GvfsUnmount => gvfs::unmount(device),
        Route::GvfsReconnect => gvfs::reconnect(device),
        Route::DiskUnmount => udisks::unmount(&device.source),
        Route::DiskEject => udisks::eject(&device.source),
        Route::ToolUnmount => unmount_mount_point(device),
        Route::Unsupported => Err(DeviceError::new("this device does not offer that")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(kind: DeviceKind, source: &str) -> Device {
        Device {
            path: "/mnt/x".into(),
            label: "x".to_owned(),
            kind,
            source: source.to_owned(),
            offline: false,
        }
    }

    #[test]
    fn each_action_goes_to_its_service() {
        use DeviceAction::{Eject, Reconnect, Unmount};
        let gvfs = device(DeviceKind::Gvfs, "mtp://phone/");
        let disk = device(DeviceKind::Removable, "/dev/sdb1");
        let share = device(DeviceKind::Network, "host:/export");
        assert_eq!(route(&gvfs, Unmount), Route::GvfsUnmount);
        assert_eq!(route(&gvfs, Reconnect), Route::GvfsReconnect);
        assert_eq!(route(&disk, Unmount), Route::DiskUnmount);
        assert_eq!(route(&disk, Eject), Route::DiskEject);
        assert_eq!(route(&share, Unmount), Route::ToolUnmount);
    }

    // Without an address the tool is never started.
    #[test]
    fn a_gvfs_mount_without_an_address_is_left_alone() {
        let camera = device(DeviceKind::Gvfs, "afc:uuid=1");
        for action in [DeviceAction::Unmount, DeviceAction::Reconnect] {
            let refused = run(&camera, action).unwrap_err();
            assert_eq!(refused.reason(), "x has no address to mount");
        }
    }

    #[test]
    fn an_action_the_device_does_not_offer_is_refused() {
        let disk = device(DeviceKind::Fixed, "/dev/sda1");
        let refused = run(&disk, DeviceAction::Reconnect).unwrap_err();
        assert_eq!(refused.reason(), "this device does not offer that");
    }

    #[test]
    fn only_block_devices_can_be_flagged_removable() {
        assert!(!sysfs_removable("host:/export"));
        assert!(!sysfs_removable("/dev/fx-test-no-such-disk"));
    }
}
