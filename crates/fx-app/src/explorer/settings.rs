//! Applying and persisting user settings.

use super::Explorer;
use crate::settings::{Settings, back_up_unparsable};
use crate::view::SortSpec;
use std::io;

impl Explorer {
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Applies `show_hidden` to every tab (selections survive by name) and persists the settings.
    /// A save failure becomes an error notice; the new settings stay in effect for this session.
    pub fn set_settings(&mut self, settings: Settings) {
        let hidden_changed = settings.show_hidden != self.settings.show_hidden;
        let search_changed = self.search_rules_changed(&settings);
        for tab in self.windows.iter_mut().flat_map(|w| &mut w.tabs) {
            if tab.show_hidden() != settings.show_hidden {
                tab.set_show_hidden(settings.show_hidden);
            }
            if tab.folder_order() != settings.folder_order {
                tab.set_folder_order(settings.folder_order);
            }
            // Only hiding the sort column resets the sort: the Sort menu also offers hidden columns.
            let column = tab.sort().column.list_column();
            if self.settings.column_shown(column) && !settings.column_shown(column) {
                tab.set_sort(SortSpec::default());
            }
        }
        self.session_dirty |= settings.restore_session != self.settings.restore_session;
        let free_space_changed =
            settings.measures_free_space() != self.settings.measures_free_space();
        let preload_changed = settings.preload_subfolders != self.settings.preload_subfolders;
        self.settings = settings;
        self.context_menu.rebuild(&self.settings.context_menu);
        self.apply_free_space_setting(free_space_changed);
        if preload_changed {
            for w in 0..self.windows.len() {
                self.maybe_preload(w);
            }
        }
        if hidden_changed {
            self.reload_tree();
        }
        if search_changed {
            self.restart_searches();
        }
        let saved = self.save_settings();
        self.report_save("settings", saved);
    }

    fn save_settings(&mut self) -> io::Result<()> {
        let Some(path) = self.settings_path.clone() else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no config directory available",
            ));
        };
        if let Some(backup) = back_up_unparsable(&path)? {
            let file = backup.display().to_string();
            self.notify_error(crate::tr("context_menu.backed_up", &[("file", &file)]));
        }
        self.settings.save_to(&path)
    }
}
