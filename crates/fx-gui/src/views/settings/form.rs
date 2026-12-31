//! What the rows of the settings pages read and edit.

use fx_app::{Explorer, MenuEditor, Settings};

/// Mutable state the rows edit.
pub(super) struct Form<'a> {
    pub(super) draft: &'a mut Settings,
    pub(super) start_text: &'a mut String,
    pub(super) current_folder: &'a str,
    /// Set by the button that opens the saved servers.
    pub(super) manage_servers: &'a mut bool,
    /// Read for what the draft does not hold.
    pub(super) explorer: &'a Explorer,
    pub(super) menu: &'a mut MenuEditor,
    /// Set by the button that opens `settings.toml`.
    pub(super) open_settings_file: &'a mut bool,
}
