//! Custom context menu entries: the resolved list, what they apply to, and running them.

use super::{Explorer, open_with_system};
use crate::bulk_rename::Item;
use crate::context_menu::{LoadedEntry, MenuNode, Selection, Warning, expand, menu_tree, run};
use crate::i18n::tr;
use crate::location::is_archive_folder;
use crate::remote_paths::is_remote_path;
use fx_core::Location;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

impl Explorer {
    /// Settings entries followed by drop-ins.
    pub fn menu_entries(&self) -> &[LoadedEntry] {
        self.context_menu.entries()
    }

    /// Entries and files that were skipped.
    pub fn menu_warnings(&self) -> &[Warning] {
        self.context_menu.warnings()
    }

    /// Where the settings are stored, if anywhere.
    pub fn settings_path(&self) -> Option<&Path> {
        self.settings_path.as_deref()
    }

    /// The custom lines of the menu for `selection`.
    pub fn custom_menu(&self, selection: &Selection) -> Vec<MenuNode> {
        menu_tree(self.context_menu.entries(), selection)
    }

    /// The selected rows of the active tab; `None` where custom entries are not offered.
    pub fn menu_selection_rows(&self) -> Option<Selection> {
        self.menu_selection_of(self.active().selection())
    }

    /// These rows of the active tab, such as a right-clicked row that is not selected yet.
    pub fn menu_selection_of(&self, rows: Vec<usize>) -> Option<Selection> {
        let selection = self.menu_selection_background()?;
        let items = self.items_of(rows);
        (!items.is_empty()).then_some(Selection { items, ..selection })
    }

    /// The empty area of the active tab's folder.
    pub fn menu_selection_background(&self) -> Option<Selection> {
        let folder = self.active().local_path()?;
        (!self.is_archive_location(folder)).then(|| Selection {
            folder: folder.to_path_buf(),
            items: Vec::new(),
        })
    }

    /// A folder outside the listing, such as one in the sidebar. Touches the disk to rule out archives.
    pub fn menu_selection_folder(&self, path: &Path) -> Option<Selection> {
        let local = !is_remote_path(path) && !Location::from(path).is_remote();
        if !local || is_archive_folder(path) {
            return None;
        }
        Some(Selection {
            folder: path.parent().unwrap_or(path).to_path_buf(),
            items: vec![Item {
                path: PathBuf::from(path),
                is_dir: true,
            }],
        })
    }

    /// Runs the entry at `index` of [`Explorer::menu_entries`] in the background; failures become notices.
    pub fn run_menu_entry(&mut self, index: usize, selection: &Selection) {
        let Some(loaded) = self.context_menu.entries().get(index) else {
            return;
        };
        let entry = &loaded.entry;
        let name = entry.display_label(crate::i18n::current()).to_owned();
        let wait = entry.wait;
        let invocations = expand(entry, selection);
        let folder = selection.folder.clone();
        let errors = self.error_tx.clone();
        let wake = Arc::clone(&self.wake);
        thread::spawn(move || {
            run(&name, wait, &invocations, &folder, |message| {
                // A send only fails once the Explorer is gone.
                let _ = errors.send(message);
                wake();
            });
        });
    }

    /// Opens `settings.toml` in the system's editor, writing it first if there is none yet.
    pub fn open_settings_file(&mut self) {
        let Some(path) = self.settings_path.clone() else {
            return;
        };
        let written = match path.exists() {
            true => Ok(()),
            false => self.settings.save_to(&path),
        };
        if let Err(error) = written.and_then(|()| open_with_system(&path)) {
            let text = tr("context_menu.open_failed", &[("error", &error.to_string())]);
            self.notify_error(text);
        }
    }

    /// Picks up edits of `settings.toml` entries and drop-ins; call when a window gains focus.
    /// Other settings are left alone, and a file that does not parse keeps the entries in use.
    pub fn reload_context_menu_if_changed(&mut self) -> bool {
        let Some(path) = &self.settings_path else {
            return false;
        };
        self.context_menu
            .reload_if_changed(path, &mut self.settings.context_menu)
    }
}
