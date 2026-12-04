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
