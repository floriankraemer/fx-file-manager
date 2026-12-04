//! "Always keep on this device" and "Free up space" for sync-provider placeholders.

use super::Explorer;
use fx_core::{CloudPin, set_cloud_pin};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

impl Explorer {
    /// Whether any of `rows` is a placeholder, which is when the Windows submenu is offered.
    pub fn rows_have_cloud(&self, rows: &[usize]) -> bool {
        let tab = self.active();
        let crate::tab::LoadState::Loaded(view) = tab.state() else {
            return false;
        };
        let cloud = |row: usize| {
            let index = tab.order().get(row).copied();
            index.is_some_and(|i| view.listing.entries[i as usize].cloud.is_some())
        };
        rows.iter().copied().any(cloud)
    }

    /// Pins or unpins the selected files in the background; each failure becomes a notice with its reason.
    /// The new state shows once the folder is listed again.
    pub fn set_cloud_pin(&mut self, pin: CloudPin) {
        if self.active().location().is_remote() {
            return;
        }
        let paths: Vec<PathBuf> = self
            .active()
            .selection()
            .into_iter()
            .filter_map(|row| self.entry_path(row))
            .collect();
        let (tx, wake) = (self.error_tx.clone(), Arc::clone(&self.wake));
        thread::spawn(move || {
            for failure in pin_all(&paths, pin) {
                let _ = tx.send(failure);
            }
            wake();
        });
    }
}

fn pin_all(paths: &[PathBuf], pin: CloudPin) -> Vec<String> {
    paths.iter().filter_map(|path| pin_one(path, pin)).collect()
}

fn pin_one(path: &Path, pin: CloudPin) -> Option<String> {
    let error = set_cloud_pin(path, pin).err()?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let text = error.to_string();
    let reason = text.split(" (os error ").next().unwrap_or(&text);
    Some(crate::tr(
        "cloud.pin_failed",
        &[("name", &name), ("reason", reason)],
    ))
}
