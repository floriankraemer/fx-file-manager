//! Sidebar locations, probed in the background: checking which folders and drives exist can block on a dead mount.

use super::Explorer;
use crate::places::{Place, places};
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

    /// The locations of the latest finished probe, once. `None` until a new one arrived.
    pub fn take_places(&mut self) -> Option<Vec<Place>> {
        self.fresh_places.take()
    }

    pub(super) fn apply_places(&mut self) -> bool {
        let mut changed = false;
        while let Ok(found) = self.places_rx.try_recv() {
            self.places_probing = false;
            self.set_drives(&found);
            self.fresh_places = Some(found);
            changed = true;
        }
        changed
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
