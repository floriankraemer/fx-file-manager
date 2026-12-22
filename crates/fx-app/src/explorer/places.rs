//! Sidebar locations, probed in the background: checking which folders and drives exist can block on a dead mount.

use super::Explorer;
use crate::places::{Place, places, portable_places};
use crate::probe::timed;
use fx_core::{Device, DeviceAction, run_device_action};
use std::sync::Arc;
use std::thread;

impl Explorer {
    /// Probes the sidebar locations on a worker thread; the answer arrives through [`Explorer::poll`] and [`Explorer::take_places`].
    /// A probe that is still running (a dead mount) is not started again, so threads cannot pile up.
    pub fn refresh_places(&mut self) {
        if self.places_probing {
            log::debug!("places probe still running, skipped");
            return;
        }
        self.places_probing = true;
        let tx = self.places_tx.clone();
        let wake = Arc::clone(&self.wake);
        thread::spawn(move || {
            let found = timed("places probe", "sidebar", places);
            let _ = tx.send(found);
            wake();
        });
        self.refresh_portable_places();
    }

    /// Phones and cameras come from the shell namespace, which can hang: they arrive on their own and join the sidebar when ready.
    fn refresh_portable_places(&mut self) {
        if cfg!(not(windows)) || self.portable_probing {
            return;
        }
        self.portable_probing = true;
        let tx = self.portable_tx.clone();
        let wake = Arc::clone(&self.wake);
        thread::spawn(move || {
            let found = timed("portable devices probe", "sidebar", portable_places);
            let _ = tx.send(found);
            wake();
        });
    }

    /// Ejects, unmounts, disconnects or reconnects `device` on a worker thread: the OS can take seconds, or refuse while the device is busy.
    /// A refusal shows as an error notice with the OS's reason. After a success the sidebar locations and free space are probed again.
    pub fn run_device_action(&mut self, device: Device, action: DeviceAction) {
        let places_tx = self.places_tx.clone();
        let error_tx = self.error_tx.clone();
        let wake = Arc::clone(&self.wake);
        thread::spawn(move || {
            let done = timed("device action", &device.label, || {
                run_device_action(&device, action)
            });
            match done {
                Ok(()) => {
                    let _ = places_tx.send(places());
                }
                Err(err) => {
                    let _ = error_tx.send(failure_text(&device, action, err.reason()));
                }
            }
            wake();
        });
    }

    /// Connects the network folder on a worker thread (Windows may ask for credentials and the server may be slow).
    /// On success the sidebar locations are probed again and the connected folder opens in the active tab.
    #[cfg(windows)]
    pub fn connect_network_folder(&mut self, folder: fx_core::NetworkFolder) {
        let places_tx = self.places_tx.clone();
        let connected_tx = self.connected_tx.clone();
        let error_tx = self.error_tx.clone();
        let wake = Arc::clone(&self.wake);
        thread::spawn(move || {
            let done = timed("network connect", &folder.share, || {
                fx_core::connect_network_folder(&folder)
            });
            match done {
                Ok(path) => {
                    let _ = places_tx.send(places());
                    let _ = connected_tx.send(path);
                }
                Err(err) => {
                    let text = crate::tr(
                        "notice.connect_failed",
                        &[("share", &folder.share), ("reason", err.reason())],
                    );
                    let _ = error_tx.send(text);
                }
            }
            wake();
        });
    }

    /// Opens the folders that finished connecting. Returns true if there was one.
    #[cfg(windows)]
    fn open_connected(&mut self) -> bool {
        let Ok(path) = self.connected_rx.try_recv() else {
            return false;
        };
        self.navigate(path);
        true
    }

    #[cfg(not(windows))]
    fn open_connected(&mut self) -> bool {
        false
    }

    /// The locations of the latest finished probe, once. `None` until a new one arrived.
    pub fn take_places(&mut self) -> Option<Vec<Place>> {
        self.fresh_places.take()
    }

    pub(super) fn apply_places(&mut self) -> bool {
        let mut changed = self.open_connected();
        while let Ok(found) = self.places_rx.try_recv() {
            self.places_probing = false;
            self.base_places = found;
            changed = true;
        }
        while let Ok(found) = self.portable_rx.try_recv() {
            self.portable_probing = false;
            self.portable_places = found;
            changed = true;
        }
        if changed {
            self.publish_places();
        }
        changed
    }

    fn publish_places(&mut self) {
        let mut all = self.base_places.clone();
        all.extend(self.portable_places.iter().cloned());
        self.set_drives(&all);
        self.fresh_places = Some(all);
    }
}

fn failure_text(device: &Device, action: DeviceAction, reason: &str) -> String {
    let key = match action {
        DeviceAction::Eject => "notice.eject_failed",
        DeviceAction::Unmount => "notice.unmount_failed",
        DeviceAction::SafelyRemove => "notice.remove_failed",
        DeviceAction::Disconnect => "notice.disconnect_failed",
        DeviceAction::Reconnect => "notice.reconnect_failed",
    };
    crate::tr(key, &[("name", &device.label), ("reason", reason)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer::tests::settle;
    use crate::place_group::PlaceGroup;
    use fx_core::DeviceKind;
    use std::path::PathBuf;

    fn device() -> Device {
        Device {
            path: PathBuf::from("/media/stick"),
            label: "Stick".to_owned(),
            kind: DeviceKind::Fixed,
            source: "/dev/none".to_owned(),
            offline: false,
        }
    }

    fn place(label: &str) -> Place {
        Place {
            label: label.to_owned(),
            path: PathBuf::from(label),
            group: PlaceGroup::Devices,
            bookmark: None,
            share: None,
            device: None,
        }
    }

    fn explorer() -> (tempfile::TempDir, Explorer) {
        let dir = tempfile::tempdir().unwrap();
        let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
        settle(&mut explorer);
        (dir, explorer)
    }

    #[test]
    fn each_refused_action_has_its_own_message() {
        use DeviceAction::{Disconnect, Eject, Reconnect, SafelyRemove, Unmount};
        let cases = [
            (Eject, "notice.eject_failed"),
            (Unmount, "notice.unmount_failed"),
            (SafelyRemove, "notice.remove_failed"),
            (Disconnect, "notice.disconnect_failed"),
            (Reconnect, "notice.reconnect_failed"),
        ];
        for (action, key) in cases {
            let expected = crate::tr(key, &[("name", "Stick"), ("reason", "busy")]);
            assert_eq!(failure_text(&device(), action, "busy"), expected);
        }
    }

    #[test]
    fn portable_devices_join_the_places_that_arrived_earlier() {
        let (_dir, mut explorer) = explorer();
        explorer.places_tx.send(vec![place("home")]).unwrap();
        assert!(explorer.apply_places());
        assert_eq!(explorer.take_places(), Some(vec![place("home")]));
        explorer.portable_tx.send(vec![place("phone")]).unwrap();
        assert!(explorer.apply_places());
        assert_eq!(
            explorer.take_places(),
            Some(vec![place("home"), place("phone")])
        );
        assert!(!explorer.apply_places());
    }

    #[test]
    fn a_running_probe_is_not_started_again() {
        let (_dir, mut explorer) = explorer();
        explorer.places_probing = true;
        explorer.refresh_places();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!explorer.apply_places());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_refused_device_action_shows_the_reason() {
        let (_dir, mut explorer) = explorer();
        explorer.run_device_action(device(), DeviceAction::SafelyRemove);
        let text = explorer
            .error_rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        let reason = "this device does not offer that";
        assert_eq!(
            text,
            failure_text(&device(), DeviceAction::SafelyRemove, reason)
        );
    }
}
