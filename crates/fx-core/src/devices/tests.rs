use super::*;
use DeviceAction::{Disconnect, Eject, Reconnect, SafelyRemove, Unmount};

fn device(kind: DeviceKind, path: &str) -> Device {
    Device {
        path: PathBuf::from(path),
        label: path.to_owned(),
        kind,
        source: String::new(),
        offline: false,
    }
}

#[test]
fn removable_media_is_ejected_and_safely_removed_on_windows() {
    assert_eq!(
        actions_for(DeviceKind::Removable, false, false, Os::Windows),
        [SafelyRemove]
    );
    assert_eq!(
        actions_for(DeviceKind::Removable, false, false, Os::Linux),
        [Eject]
    );
    assert_eq!(
        actions_for(DeviceKind::Optical, false, false, Os::Windows),
        [Eject]
    );
}

#[test]
fn a_fixed_disk_is_only_unmounted_on_linux_and_never_the_root() {
    assert_eq!(
        actions_for(DeviceKind::Fixed, false, false, Os::Linux),
        [Unmount]
    );
    assert!(actions_for(DeviceKind::Fixed, false, true, Os::Linux).is_empty());
    assert!(actions_for(DeviceKind::Fixed, false, false, Os::Windows).is_empty());
    assert!(actions_for(DeviceKind::Fixed, false, false, Os::Mac).is_empty());
}

#[test]
fn network_drives_differ_by_os_and_connection() {
    assert_eq!(
        actions_for(DeviceKind::Network, false, false, Os::Windows),
        [Disconnect]
    );
    assert_eq!(
        actions_for(DeviceKind::Network, true, false, Os::Windows),
        [Reconnect, Disconnect]
    );
    assert_eq!(
        actions_for(DeviceKind::Network, true, false, Os::Linux),
        [Unmount]
    );
}

#[test]
fn gvfs_mounts_can_be_unmounted_and_reconnected_and_phones_have_no_action() {
    for os in [Os::Linux, Os::Mac, Os::Windows] {
        assert_eq!(
            actions_for(DeviceKind::Gvfs, false, false, os),
            [Unmount, Reconnect]
        );
        assert!(actions_for(DeviceKind::Portable, false, false, os).is_empty());
    }
}

#[test]
fn only_removable_and_optical_devices_have_an_inline_eject() {
    for kind in [DeviceKind::Removable, DeviceKind::Optical] {
        let device = device(kind, "/media/x");
        assert_eq!(device.eject_action(), device.actions().first().copied());
        assert!(device.eject_action().is_some());
    }
    for kind in [
        DeviceKind::Fixed,
        DeviceKind::Network,
        DeviceKind::Gvfs,
        DeviceKind::Portable,
    ] {
        assert_eq!(device(kind, "/x/y").eject_action(), None, "{kind:?}");
    }
}

#[test]
fn the_filesystem_root_is_the_system_root() {
    assert!(device(DeviceKind::Fixed, "/").is_system_root());
    assert!(!device(DeviceKind::Fixed, "/mnt/data").is_system_root());
}

#[test]
fn os_error_suffixes_are_stripped() {
    assert_eq!(strip_os_error("No such file (os error 2)"), "No such file");
    assert_eq!(strip_os_error("plain"), "plain");
    let error = DeviceError::from(std::io::Error::from_raw_os_error(2));
    assert!(!error.reason().contains("os error"), "{error}");
    assert!(!error.to_string().is_empty());
}

#[test]
fn percent_decode_handles_escapes_strays_and_utf8() {
    assert_eq!(percent_decode("a%20b"), "a b");
    assert_eq!(percent_decode("100%"), "100%");
    assert_eq!(percent_decode("%zz%4"), "%zz%4");
    assert_eq!(percent_decode("%e2%82%AC"), "\u{20ac}");
    assert_eq!(percent_decode("%ff"), "\u{fffd}");
}

#[cfg(not(windows))]
#[test]
fn only_windows_has_a_separate_list_of_phones() {
    assert_eq!(discover_portable(), []);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod tools {
    use super::*;
    use std::os::unix::process::ExitStatusExt;
    use std::process::{ExitStatus, Output};

    fn output(stdout: &str, stderr: &str) -> Output {
        Output {
            status: ExitStatus::from_raw(1 << 8),
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
    }

    #[test]
    fn a_failed_tool_reports_stderr_first_then_stdout_then_the_status() {
        assert_eq!(tool_failure(&output("out", " err \n")), "err");
        assert_eq!(tool_failure(&output("out\n", "")), "out");
        assert!(tool_failure(&output("", "")).contains('1'));
    }

    #[test]
    fn a_tool_that_is_not_installed_is_an_error() {
        let error = run_tool("fx-test-no-such-tool", &[]).unwrap_err();
        assert!(!error.reason().is_empty());
    }
}
