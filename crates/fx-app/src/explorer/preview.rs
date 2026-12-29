//! The preview pane's target: the one regular file selected in the active tab.

use super::Explorer;
use crate::preview::{PreviewContent, PreviewMode};
use crate::tab::LoadState;
use fx_core::EntryKind;
use std::path::{Path, PathBuf};
use std::time::Instant;

impl Explorer {
    /// Aims the preview at the active tab's single selected file, or at nothing. Cheap when the target is unchanged.
    pub fn request_preview(&mut self) {
        let target = self.preview_target();
        let networked = self.preview_networked();
        self.preview.request(target, networked);
    }

    pub fn preview_content(&self) -> &PreviewContent {
        self.preview.content()
    }

    pub fn preview_path(&self) -> Option<&Path> {
        self.preview.path()
    }

    pub fn preview_mode(&self) -> PreviewMode {
        self.preview.mode()
    }

    /// Lasts until fx closes.
    pub fn set_preview_mode(&mut self, mode: PreviewMode) {
        self.preview.set_mode(mode);
    }

    /// Whether the previewed file has both a rendered form and a source to switch between.
    pub fn preview_has_modes(&self) -> bool {
        self.preview.has_modes()
    }

    /// Loads a file on network storage that was held back.
    pub fn confirm_preview(&mut self) {
        self.preview.confirm();
    }

    /// When the preview's debounce ends; the UI should repaint then.
    pub fn next_preview_deadline(&self) -> Option<Instant> {
        self.preview.next_deadline()
    }

    pub(super) fn apply_preview(&mut self) -> bool {
        self.preview.poll(Instant::now())
    }

    fn preview_networked(&self) -> bool {
        match self.active().state() {
            LoadState::Loaded(view) => view.storage.is_networked(),
            _ => false,
        }
    }

    /// Remote locations and archive entries are not local files, so they get no preview.
    fn preview_target(&self) -> Option<PathBuf> {
        let tab = self.active();
        if tab.location().is_remote() || tab.selection_len() != 1 {
            return None;
        }
        let LoadState::Loaded(view) = tab.state() else {
            return None;
        };
        if view.archive.is_some() {
            return None;
        }
        let row = *tab.selection().first()?;
        let entry = &view.listing.entries[*tab.order().get(row)? as usize];
        if entry.kind == EntryKind::Dir {
            return None;
        }
        Some(tab.path().join(view.listing.name(entry)))
    }
}
