//! Free space of the sidebar drives, refreshed on events only: sidebar load, a finished transfer and window focus.

use super::Explorer;
use crate::free_space::drives_holding;
use fx_core::SpaceInfo;
use std::path::{Path, PathBuf};

impl Explorer {
    /// Free space of the sidebar drive `drive`. `None` for a drive that is not measured, and always when neither the bar nor the value is shown.
    pub fn free_space(&self, drive: &Path) -> Option<SpaceInfo> {
        if !self.settings.measures_free_space() {
            return None;
        }
        self.space.get(drive)
    }

    /// Measures every sidebar drive again, at most once per drive every 5 seconds. The GUI calls it when a window gains focus.
    /// Does nothing when neither the bar nor the value is shown.
    pub fn refresh_free_space(&mut self) {
        let drives = self.space.drives().to_vec();
        self.probe_free_space(&drives);
    }

    pub(super) fn set_drives(&mut self, places: &[crate::places::Place]) {
        let drives = places
            .iter()
            .filter(|p| p.group == crate::PlaceGroup::Devices)
            .filter(|p| {
                p.device
                    .as_ref()
                    .is_none_or(|d| d.kind != fx_core::DeviceKind::Portable)
            })
            .map(|p| p.path.clone())
            .collect();
        self.space.set_drives(drives);
        self.refresh_free_space();
    }

    /// Measures the drives that hold `paths`, e.g. the folders a finished transfer wrote to.
    pub(super) fn refresh_free_space_of(&mut self, paths: &[PathBuf]) {
        let drives = drives_holding(self.space.drives(), paths);
        self.probe_free_space(&drives);
    }

    /// Turning the setting off forgets the measurements; turning it on measures right away.
    pub(super) fn apply_free_space_setting(&mut self, changed: bool) {
        if !changed {
            return;
        }
        self.space.reset();
        self.refresh_free_space();
    }

    pub(super) fn apply_free_space(&mut self) -> bool {
        self.space.drain()
    }

    pub(super) fn probe_free_space(&mut self, drives: &[PathBuf]) {
        if !self.settings.measures_free_space() {
            return;
        }
        self.space.probe(drives, &self.wake);
    }
}
