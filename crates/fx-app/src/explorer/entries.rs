//! Acting on the rows of the active tab: opening and helper errors.

use super::Explorer;
use super::chooser::open_with_chooser;
use super::open::OpenTarget;
use crate::bulk_rename::Item;
use crate::remote_paths::{child_of, is_remote_path, path_of};
use crate::tab::LoadState;
use fx_core::EntryKind;
use std::path::PathBuf;
use std::sync::Arc;

impl Explorer {
    /// Enters a directory (or a symlink to one); opens anything else with the system handler.
    /// Does nothing while the tab is not loaded.
    pub fn activate(&mut self, row: usize) {
        let tab = self.active();
        let LoadState::Loaded(view) = tab.state() else {
            return;
        };
        let Some(&index) = tab.order().get(row) else {
            return;
        };
        let entry = &view.listing.entries[index as usize];
        let Some(location) = child_of(tab.location(), view.listing.name(entry)) else {
            return;
        };
        self.open_path(path_of(&location), entry.kind, OpenTarget::ThisTab);
    }

    /// Lets the user pick the application for the file at `row`; shows a notice when the system has no chooser.
    pub fn open_with(&mut self, row: usize) {
        let Some(path) = self.entry_path(row) else {
            return;
        };
        if self.refuse_remote_open(is_remote_path(&path)) {
            return;
        }
        if self.refuse_unavailable(self.inside_archive(&path)) {
            return;
        }
        let tx = self.error_tx.clone();
        let wake = Arc::clone(&self.wake);
        open_with_chooser(&path, move || {
            let _ = tx.send(crate::t("notice.open_with_unavailable").to_owned());
            wake();
        });
    }

    /// Shows the errors background helpers reported. Returns true if there were any.
    pub(super) fn apply_helper_errors(&mut self) -> bool {
        let mut changed = false;
        while let Ok(text) = self.error_rx.try_recv() {
            self.notify_error(text);
            changed = true;
        }
        changed
    }

    /// Opens the folder at `row` in a new tab. Non-folders are ignored.
    pub fn open_in_new_tab(&mut self, row: usize) {
        let Some((path, kind)) = self.entry_path(row).zip(self.entry_kind(row)) else {
            return;
        };
        self.open_path(path, kind, OpenTarget::NewTab);
    }

    /// Full path of a visible row of the active tab.
    pub fn entry_path(&self, row: usize) -> Option<PathBuf> {
        let tab = self.active();
        child_of(tab.location(), tab.name_at(row)?).map(|location| path_of(&location))
    }

    /// Whether `count` selected entries of the active tab can be renamed. Bulk rename works on local folders only.
    pub fn can_rename(&self, count: usize) -> bool {
        let single_or_local = count == 1 || !self.active().location().is_remote();
        count > 0 && self.active_caps().rename && single_or_local
    }

    /// The selected rows of the active tab as bulk rename items, in listing order.
    pub fn selection_items(&self) -> Vec<Item> {
        self.items_of(self.active().selection())
    }

    /// The entries at these rows of the active tab, in row order.
    pub(super) fn items_of(&self, mut rows: Vec<usize>) -> Vec<Item> {
        rows.sort_unstable();
        rows.into_iter()
            .filter_map(|row| {
                let is_dir = self.entry_kind(row)? == EntryKind::Dir;
                Some(Item {
                    path: self.entry_path(row)?,
                    is_dir,
                })
            })
            .collect()
    }

    pub(super) fn entry_kind(&self, row: usize) -> Option<EntryKind> {
        let tab = self.active();
        let LoadState::Loaded(view) = tab.state() else {
            return None;
        };
        let index = *tab.order().get(row)?;
        Some(view.listing.entries[index as usize].kind)
    }
}
