//! The shared clipboard, drag and drop, and the copy/move transfer queue.

use super::Explorer;
use crate::clipboard::{ClipboardFiles, SystemClipboard};
use crate::jobs::{Finished, Work};
use crate::ops::{NoticeKind, display_name};
use crate::remote_paths::{is_remote_path, remote_of};
use crate::transfers::TransferInfo;
use fx_core::{Op, Request, Resolution};
use std::path::{Path, PathBuf};

impl Explorer {
    /// Shares the file clipboard with other programs; without this it stays inside fx.
    pub fn set_system_clipboard(&mut self, system: Box<dyn SystemClipboard>) {
        self.clipboard.connect(system);
    }

    /// Re-reads the system clipboard for `can_paste`; a UI calls this when one of its windows gains focus.
    pub fn refresh_clipboard(&mut self) {
        self.clipboard.refresh();
    }

    /// Puts the entries at `rows` on the clipboard. `cut = true` moves them on paste.
    pub fn copy_to_clipboard(&mut self, rows: &[usize], cut: bool) {
        let paths = rows
            .iter()
            .filter_map(|&row| self.entry_path(row))
            .collect();
        self.copy_paths_to_clipboard(paths, cut);
    }

    /// Like [`Explorer::copy_to_clipboard`], for paths that are not rows of the active listing
    /// (e.g. folders in the tree).
    pub fn copy_paths_to_clipboard(&mut self, paths: Vec<PathBuf>, cut: bool) {
        if paths.is_empty() {
            return self.notify(NoticeKind::Error, crate::t("notice.nothing_selected"));
        }
        let archived = !self.archive_parents(&paths).is_empty();
        if self.refuse_read_only(cut && archived) {
            return;
        }
        // Paths inside an archive or on a server do not exist for other programs, so those stay inside fx.
        let share = !archived && !paths.iter().any(|path| is_remote_path(path));
        self.clipboard.set(ClipboardFiles { paths, cut }, share);
    }

    pub fn can_paste(&self) -> bool {
        self.clipboard.has_files()
    }

    /// Pastes the clipboard into `folder` (default: the active tab's folder) as a background transfer.
    /// A cut clipboard is spent; cutting into the item's own folder does nothing.
    pub fn paste(&mut self, folder: Option<PathBuf>) {
        let Some(ClipboardFiles { paths, cut }) = self.clipboard.contents() else {
            return;
        };
        let dest = folder.unwrap_or_else(|| self.active().folder_path().to_path_buf());
        if self.refuse_read_only(self.is_archive_location(&dest)) {
            return;
        }
        if cut {
            self.clipboard.spend();
        }
        self.transfer_into(paths, &dest, !cut);
    }

    /// Copies (`copy = true`) or moves `sources` into the folder `dest` as a background transfer.
    /// A move into the item's own folder does nothing. Entries from inside an archive are always
    /// extracted, which leaves the archive as it is; nothing can be dropped into one.
    /// A drag between a server and anything else is always a copy.
    pub fn drop_into(&mut self, sources: Vec<PathBuf>, dest: &Path, copy: bool) {
        let copy = copy || Self::crosses_servers(&sources, dest);
        self.transfer_into(sources, dest, copy);
    }

    fn transfer_into(&mut self, sources: Vec<PathBuf>, dest: &Path, copy: bool) {
        if self.refuse_read_only(self.is_archive_location(dest)) {
            return;
        }
        let archived = self.archive_parents(&sources);
        let (members, sources): (Vec<PathBuf>, Vec<PathBuf>) = sources
            .into_iter()
            .partition(|src| src.parent().is_some_and(|p| archived.contains(p)));
        if !self.refuse_remote_archive(is_remote_path(dest) && !members.is_empty()) {
            self.extract_into(&members, dest);
        }
        self.transfer_files(sources, dest, copy);
        self.poll_transfers();
    }

    fn transfer_files(&mut self, sources: Vec<PathBuf>, dest: &Path, copy: bool) {
        let sources: Vec<PathBuf> = sources
            .into_iter()
            .filter(|src| copy || src.parent() != Some(dest))
            .collect();
        if sources.is_empty() {
            return;
        }
        if is_remote_path(dest) || sources.iter().any(|src| is_remote_path(src)) {
            return self.transfer_remote(sources, dest, copy);
        }
        let op = if copy { Op::Copy } else { Op::Move };
        let mut req = Request::into_dir(&sources, dest, op, self.settings.conflict_policy.into());
        if self.settings.copy_workers > 0 {
            req.overrides.workers = Some(self.settings.copy_workers as usize);
        }
        req.overrides.verify = self.settings.verify_copies;
        let key = if copy {
            "transfer.copying"
        } else {
            "transfer.moving"
        };
        let label = crate::tn(key, sources.len() as u64, &[("dest", &display_name(dest))]);
        self.transfers.submit(Work::Copy(req), label);
    }

    /// Copy, move and archive jobs for a transfer panel, oldest first.
    pub fn transfers(&self) -> Vec<TransferInfo> {
        self.transfers.infos()
    }

    pub fn has_transfers(&self) -> bool {
        !self.transfers.is_empty()
    }

    /// True while a transfer runs or waits; a UI should then poll about ten times a second.
    pub fn transfers_active(&self) -> bool {
        self.transfers.active()
    }

    pub fn pause_transfer(&self, id: u64) {
        self.transfers.pause(id);
    }

    /// Also answers "disk full" with retry.
    pub fn resume_transfer(&self, id: u64) {
        self.transfers.resume(id);
    }

    pub fn cancel_transfer(&mut self, id: u64) {
        self.transfers.cancel(id);
    }

    /// Answers "disk full" with skip: files that do not fit fail instead of pausing.
    pub fn skip_disk_full(&self, id: u64) {
        self.transfers.skip_disk_full(id);
    }

    /// Whether a file at `dst` can be replaced: a server replaces by staging and renaming, so it needs rename.
    pub fn can_replace_at(&self, dst: &Path) -> bool {
        let Some(remote) = remote_of(dst) else {
            return true;
        };
        self.remotes
            .connections
            .live(&remote.server)
            .is_some_and(|fs| fs.caps().rename)
    }

    pub fn answer_conflict(
        &self,
        id: u64,
        conflict: u64,
        resolution: Resolution,
        apply_to_all: bool,
    ) {
        self.transfers
            .answer(id, conflict, resolution, apply_to_all);
    }

    /// Removes a finished transfer (with errors) from the panel.
    pub fn dismiss_transfer(&mut self, id: u64) {
        self.transfers.dismiss(id);
    }

    pub(super) fn poll_transfers(&mut self) -> bool {
        let (finished, changed) = self.transfers.poll(&self.wake);
        for done in finished {
            match done {
                Finished::Apply(outcome) => self.apply_outcome(outcome),
                Finished::Open(file) => self.open_with_handler(&file),
            }
        }
        changed
    }
}

#[cfg(test)]
mod edge_tests {
    use super::*;

    #[test]
    fn copying_nothing_says_so_and_pasting_an_empty_clipboard_does_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut ex = Explorer::new(dir.path().to_path_buf(), || {});
        ex.paste(None);
        assert!(ex.take_notice().is_none());
        assert!(!ex.transfers_active());
        ex.copy_paths_to_clipboard(Vec::new(), false);
        assert_eq!(
            ex.take_notice().unwrap().text,
            crate::t("notice.nothing_selected")
        );
        assert!(!ex.can_paste());
    }
}
