//! User settings as plain data, persisted as TOML in the platform config directory.

mod archive;
mod bulk_rename;
mod choices;
mod columns;
mod paths;
mod search;
mod servers;
mod sidebar;

use crate::columns::ListColumn;
use crate::context_menu::{StoredEntry, deserialize_entries};
use crate::i18n::Language;
use crate::place_group::PlaceGroup;
use columns::LegacyColumns;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub use archive::ArchiveSettings;
pub use bulk_rename::{BulkRenameSettings, Preset};
pub use choices::{
    ConflictChoice, DateFormat, Density, DragModifier, FolderOrder, GlobScopeChoice, ViewMode,
};
pub use paths::start_dir;
pub(crate) use paths::{
    config_dir, home_dir, quarantine_corrupt, warn_no_config_dir, write_atomic,
};
pub use search::SearchSettings;
pub use servers::{ReopenFolder, ServerSettings, TabTitle};

pub const MIN_FONT_SIZE: f32 = 8.0;
pub const MAX_FONT_SIZE: f32 = 32.0;
/// Tile edge of the Icons view in points.
pub const MIN_ICON_SIZE: u32 = 48;
pub const MAX_ICON_SIZE: u32 = 256;

/// Smallest accepted `search.result_cap`.
pub const MIN_RESULT_CAP: usize = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub show_hidden: bool,
    pub confirm_delete: bool,
    pub use_trash: bool,
    /// Later launches open a window in the running process instead of starting their own,
    /// which is what lets tabs move between windows. `--multi-instance` opts out for one launch.
    pub single_instance: bool,
    /// `None` starts in the home directory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_folder: Option<PathBuf>,
    /// Theme id, e.g. `nord-dark`. Legacy `dark` and `light` are migrated on load.
    #[serde(deserialize_with = "theme_id")]
    pub theme: String,
    pub density: Density,
    /// The view new tabs start in.
    pub default_view: ViewMode,
    /// Tile edge of the Icons view in points, clamped to `MIN_ICON_SIZE..=MAX_ICON_SIZE` on load.
    pub icon_size: u32,
    /// Show previews of images and, where the OS provides them, other files in the Icons view.
    pub thumbnails: bool,
    /// Also on network storage, where reading every file for its preview can be slow.
    pub thumbnails_on_network: bool,
    /// Shown columns of the file list, left to right. Always contains `Name`.
    pub list_columns: Vec<ListColumn>,
    /// Open folders in the tree with a single click instead of a double click.
    pub tree_single_click: bool,
    /// Open folders in the list with a single click instead of a double click.
    pub list_single_click: bool,
    /// List the immediate subfolders in the background so entering one paints instantly.
    pub preload_subfolders: bool,
    /// Show the preview pane of the focused file on the right of the window.
    pub show_preview: bool,
    /// Show the network share next to a mapped drive letter in the sidebar (Windows).
    pub show_share_names: bool,
    /// Show the free space value at the right edge of local and removable drives in the sidebar.
    pub show_free_space: bool,
    /// Show the capacity bar under local and removable drives in the sidebar. With the value off too, no drive is measured.
    pub show_free_space_bar: bool,
    /// Top-to-bottom order of the sidebar groups; see [`Settings::sidebar_groups`].
    pub sidebar_order: Vec<PlaceGroup>,
    pub hidden_sidebar_groups: Vec<PlaceGroup>,
    /// `None` keeps the built-in font.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// Font size of list rows, clamped to `MIN_FONT_SIZE..=MAX_FONT_SIZE` on load.
    pub list_font_size: f32,
    /// Font size of tree rows, clamped to `MIN_FONT_SIZE..=MAX_FONT_SIZE` on load.
    pub tree_font_size: f32,
    /// Where folders sort relative to files.
    pub folder_order: FolderOrder,
    /// UI language; `system` follows the OS.
    pub language: Language,
    /// Date order of the Modified and Created columns: the language's own or ISO.
    pub date_format: DateFormat,
    /// What a paste does when an item with the same name exists.
    pub conflict_policy: ConflictChoice,
    /// Copy workers per transfer; `0` lets the copy planner decide per storage type.
    pub copy_workers: u32,
    /// Read every copied file back and compare checksums.
    pub verify_copies: bool,
    /// Reopen the windows and tabs of the last session on launch.
    pub restore_session: bool,
    /// Held while dropping dragged items, copies them instead of moving them.
    pub drag_copy_modifier: DragModifier,
    /// Shortcut overrides: command id to shortcut strings such as `"ctrl+shift+n"`. An empty list unbinds.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub keymap: BTreeMap<String, Vec<String>>,
    /// Widths the user dragged list columns to. The last column fills the rest and has none.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub list_column_widths: BTreeMap<ListColumn, f32>,
    /// Recursive search below the current folder.
    pub search: SearchSettings,
    /// Extraction limits.
    pub archive: ArchiveSettings,
    /// The bulk rename dialog.
    pub bulk_rename: BulkRenameSettings,
    /// Remote servers: connections, tab titles and transfers.
    pub servers: ServerSettings,
    /// Custom context menu entries.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "deserialize_entries"
    )]
    pub context_menu: Vec<StoredEntry>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            show_hidden: false,
            confirm_delete: true,
            use_trash: true,
            single_instance: true,
            start_folder: None,
            theme: DEFAULT_THEME.to_owned(),
            density: Density::default(),
            default_view: ViewMode::default(),
            icon_size: 96,
            thumbnails: true,
            thumbnails_on_network: false,
            list_columns: ListColumn::ALL.to_vec(),
            tree_single_click: true,
            list_single_click: false,
            preload_subfolders: true,
            show_preview: false,
            show_share_names: true,
            show_free_space: true,
            show_free_space_bar: true,
            sidebar_order: PlaceGroup::ALL.to_vec(),
            hidden_sidebar_groups: Vec::new(),
            font_family: None,
            list_font_size: 13.5,
            tree_font_size: 13.5,
            folder_order: FolderOrder::default(),
            language: Language::default(),
            date_format: DateFormat::default(),
            conflict_policy: ConflictChoice::default(),
            copy_workers: 0,
            verify_copies: false,
            restore_session: true,
            drag_copy_modifier: DragModifier::default(),
            keymap: BTreeMap::new(),
            list_column_widths: BTreeMap::new(),
            search: SearchSettings::default(),
            archive: ArchiveSettings::default(),
            bulk_rename: BulkRenameSettings::default(),
            servers: ServerSettings::default(),
            context_menu: Vec::new(),
        }
    }
}

pub const DEFAULT_THEME: &str = "nord-dark";

/// Maps the pre-theming values `dark` and `light` to their Nord themes.
fn theme_id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let id = String::deserialize(d)?;
    Ok(match id.as_str() {
        "dark" => "nord-dark".to_owned(),
        "light" => "nord-light".to_owned(),
        _ => id,
    })
}

impl Settings {
    /// Loads from [`Settings::path`]. A missing or unreadable file yields defaults; a corrupt one is moved to `settings.toml.corrupt` first.
    pub fn load() -> Self {
        match Self::path() {
            Some(path) => Self::load_from(&path),
            None => {
                warn_no_config_dir();
                Self::default()
            }
        }
    }

    pub fn load_from(path: &Path) -> Self {
        let mut settings = Self::read(path);
        settings.clamp_font_sizes();
        settings.normalize_columns();
        settings.search.normalize();
        settings.servers.normalize();
        settings
    }

    /// Parses `path` as is; any failure yields defaults.
    fn read(path: &Path) -> Self {
        let Some(text) = read_text(path) else {
            return Self::default();
        };
        let mut settings = parse_or_default(&text, path);
        let legacy = toml::from_str::<LegacyColumns>(&text).ok();
        if let Some(columns) = legacy.and_then(LegacyColumns::migrate) {
            settings.list_columns = columns;
        }
        settings
    }

    /// Keeps font sizes within `MIN_FONT_SIZE..=MAX_FONT_SIZE`; NaN falls back to the default.
    fn clamp_font_sizes(&mut self) {
        let defaults = Self::default();
        self.list_font_size = clamp_font_size(self.list_font_size, defaults.list_font_size);
        self.tree_font_size = clamp_font_size(self.tree_font_size, defaults.tree_font_size);
        self.icon_size = self.icon_size.clamp(MIN_ICON_SIZE, MAX_ICON_SIZE);
    }

    /// Swaps a custom menu entry with its neighbor and returns its new index; `None` at the end of the list.
    pub fn move_menu_entry(&mut self, index: usize, up: bool) -> Option<usize> {
        let target = match up {
            true => index.checked_sub(1)?,
            false => index + 1,
        };
        if index.max(target) >= self.context_menu.len() {
            return None;
        }
        self.context_menu.swap(index, target);
        Some(target)
    }

    /// Saves to [`Settings::path`]. Fails if there is no config directory.
    pub fn save(&self) -> io::Result<()> {
        let path = Self::path().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "no config directory available")
        })?;
        self.save_to(&path)
    }

    /// Writes a temporary file next to `path`, syncs it, then renames it over `path`, so readers never see a partial file.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(io::Error::other)?;
        write_atomic(path, &text)
    }

    /// `<config dir>/fx/themes`, where user theme files live.
    pub fn themes_dir() -> Option<PathBuf> {
        config_dir().map(|dir| dir.join("fx").join("themes"))
    }

    /// `<config dir>/fx/settings.toml`, or `None` when the platform has no config directory.
    pub fn path() -> Option<PathBuf> {
        config_dir().map(|dir| dir.join("fx").join("settings.toml"))
    }
}

/// Copies a file that no longer parses to `<name>.corrupt`, so that saving over it cannot destroy
/// the user's edits. Returns the copy.
pub(crate) fn back_up_unparsable(path: &Path) -> io::Result<Option<PathBuf>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    let text = std::str::from_utf8(&bytes);
    if text.is_ok_and(|text| toml::from_str::<Settings>(text).is_ok()) {
        return Ok(None);
    }
    let mut backup = path.as_os_str().to_owned();
    backup.push(".corrupt");
    fs::copy(path, &backup)?;
    Ok(Some(backup.into()))
}

fn read_text(path: &Path) -> Option<String> {
    match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => {
            log::warn!("cannot read settings {}: {err}", path.display());
            None
        }
    }
}

fn parse_or_default(text: &str, path: &Path) -> Settings {
    toml::from_str(text).unwrap_or_else(|err| {
        quarantine_corrupt(path, &err);
        Settings::default()
    })
}

fn clamp_font_size(size: f32, default: f32) -> f32 {
    if size.is_nan() {
        default
    } else {
        size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn sidebar_groups_follow_order_and_hide() {
        let mut s = Settings::default();
        s.move_sidebar_group(PlaceGroup::Places, PlaceGroup::Devices);
        assert_eq!(
            s.sidebar_groups(),
            [
                PlaceGroup::Bookmarks,
                PlaceGroup::Servers,
                PlaceGroup::Devices,
                PlaceGroup::Places,
                PlaceGroup::Network,
                PlaceGroup::Wsl
            ]
        );
        s.move_sidebar_group(PlaceGroup::Wsl, PlaceGroup::Bookmarks);
        s.set_sidebar_group_shown(PlaceGroup::Devices, false);
        assert_eq!(
            s.sidebar_groups(),
            [
                PlaceGroup::Wsl,
                PlaceGroup::Bookmarks,
                PlaceGroup::Servers,
                PlaceGroup::Places,
                PlaceGroup::Network
            ]
        );
        s.sidebar_order = vec![PlaceGroup::Wsl];
        assert_eq!(s.sidebar_groups().len(), 5);
    }

    #[test]
    fn corrupt_file_is_kept_as_backup_before_defaults_are_saved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        write(&path, "theme = \"mine\"\n[broken");
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.theme, Settings::default().theme);
        assert!(!path.exists());
        let backup = dir.path().join("settings.toml.corrupt");
        assert_eq!(
            fs::read_to_string(backup).unwrap(),
            "theme = \"mine\"\n[broken"
        );
    }

    #[test]
    fn roundtrips_every_field() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fx").join("settings.toml");
        let settings = Settings {
            show_hidden: true,
            confirm_delete: false,
            use_trash: false,
            single_instance: false,
            start_folder: Some(dir.path().to_path_buf()),
            theme: "solarized-dark".to_owned(),
            density: Density::Comfortable,
            default_view: ViewMode::Icons,
            icon_size: 160,
            thumbnails: false,
            thumbnails_on_network: true,
            list_columns: vec![ListColumn::Size, ListColumn::Name, ListColumn::Age],
            tree_single_click: false,
            list_single_click: true,
            preload_subfolders: false,
            show_preview: true,
            show_share_names: false,
            show_free_space: false,
            show_free_space_bar: false,
            sidebar_order: vec![PlaceGroup::Wsl, PlaceGroup::Places],
            hidden_sidebar_groups: vec![PlaceGroup::Bookmarks],
            font_family: Some("Inter".to_string()),
            list_font_size: 16.0,
            tree_font_size: 10.5,
            folder_order: FolderOrder::Bottom,
            language: Language::Uk,
            date_format: DateFormat::Iso,
            conflict_policy: ConflictChoice::OverwriteIfNewer,
            copy_workers: 6,
            verify_copies: true,
            restore_session: false,
            drag_copy_modifier: DragModifier::Shift,
            search: SearchSettings {
                result_cap: 500,
                glob_scope: GlobScopeChoice::RelativePath,
                case_sensitive: true,
                warn_root: false,
            },
            archive: ArchiveSettings {
                max_total_gib: 2,
                max_entries: 10,
                max_ratio: 20,
            },
            keymap: BTreeMap::from([
                (
                    "rename".to_owned(),
                    vec!["f2".to_owned(), "ctrl+r".to_owned()],
                ),
                ("open_settings".to_owned(), vec![]),
            ]),
            list_column_widths: BTreeMap::from([(ListColumn::Size, 120.0)]),
            bulk_rename: BulkRenameSettings::default(),
            servers: ServerSettings {
                tab_title: TabTitle::Server,
                reopen: ReopenFolder::StartingFolder,
                keepalive_secs: 0,
                ..ServerSettings::default()
            },
            context_menu: Vec::new(),
        };
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), settings);
        assert!(!path.with_extension("toml.tmp").exists());
    }

    #[test]
    fn server_settings_default_and_never_fall_below_one() {
        let defaults = ServerSettings::default();
        assert!(defaults.show_ssh_config_hosts && defaults.restore_remote_tabs);
        assert!(!defaults.remote_thumbnails);
        assert_eq!(defaults.parallel_transfers, 4);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        write(
            &path,
            "[servers]\nconnect_timeout_secs = 0\nparallel_transfers = 0\n",
        );
        let loaded = Settings::load_from(&path).servers;
        assert_eq!(
            (loaded.connect_timeout_secs, loaded.parallel_transfers),
            (1, 1)
        );
        assert_eq!(loaded.keepalive_secs, defaults.keepalive_secs);
    }

    #[test]
    fn the_old_drives_group_name_reads_as_devices() {
        #[derive(serde::Deserialize)]
        struct Holder {
            order: Vec<PlaceGroup>,
        }
        let holder: Holder = toml::from_str("order = [\"drives\", \"servers\"]").unwrap();
        assert_eq!(holder.order, [PlaceGroup::Devices, PlaceGroup::Servers]);
    }

    #[test]
    fn columns_hide_show_and_move_but_name_stays() {
        let mut s = Settings::default();
        s.set_column_shown(ListColumn::Name, false);
        s.set_column_shown(ListColumn::Ext, false);
        s.move_column(ListColumn::Age, ListColumn::Name);
        assert_eq!(
            s.list_columns,
            [
                ListColumn::Age,
                ListColumn::Name,
                ListColumn::Size,
                ListColumn::Modified,
                ListColumn::Created
            ]
        );
        s.set_column_shown(ListColumn::Ext, true);
        assert_eq!(s.list_columns.last(), Some(&ListColumn::Ext));
        assert_eq!(s.column_width(ListColumn::Size), 80.0);
        s.list_column_widths.insert(ListColumn::Size, 1.0);
        assert_eq!(s.column_width(ListColumn::Size), 50.0);
    }

    #[test]
    fn legacy_column_flags_become_a_column_list() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        write(&path, "show_ext_column = false\n");
        assert_eq!(
            Settings::load_from(&path).list_columns,
            [
                ListColumn::Name,
                ListColumn::Size,
                ListColumn::Modified,
                ListColumn::Age
            ]
        );
        write(
            &path,
            "show_age_column = false\nlist_columns = [\"size\", \"size\"]\n",
        );
        assert_eq!(
            Settings::load_from(&path).list_columns,
            [ListColumn::Name, ListColumn::Size]
        );
    }

    #[test]
    fn created_follows_modified_by_default_but_is_not_forced_into_a_saved_list() {
        let all = Settings::default().list_columns;
        let modified = all.iter().position(|c| *c == ListColumn::Modified);
        let created = all.iter().position(|c| *c == ListColumn::Created);
        assert_eq!(created, modified.map(|i| i + 1));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        write(&path, "list_columns = [\"name\", \"modified\", \"age\"]\n");
        let mut loaded = Settings::load_from(&path);
        assert_eq!(
            loaded.list_columns,
            [ListColumn::Name, ListColumn::Modified, ListColumn::Age]
        );

        loaded.set_column_shown(ListColumn::Created, true);
        loaded.list_column_widths.insert(ListColumn::Created, 150.0);
        loaded.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), loaded);
    }

    #[test]
    fn legacy_theme_values_are_migrated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        for (old, new) in [
            ("dark", "nord-dark"),
            ("light", "nord-light"),
            ("dracula", "dracula"),
        ] {
            write(&path, &format!("theme = \"{old}\"\n"));
            assert_eq!(Settings::load_from(&path).theme, new);
        }
        assert_eq!(Settings::default().theme, DEFAULT_THEME);
    }

    #[test]
    fn search_defaults() {
        let search = Settings::default().search;
        assert_eq!(search.result_cap, 100_000);
        assert_eq!(search.glob_scope, GlobScopeChoice::Name);
        assert!(!search.case_sensitive);
        assert!(search.warn_root);
    }

    #[test]
    fn search_table_is_read_with_snake_case_scope_and_partial_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        write(&path, "[search]\nglob_scope = \"relative_path\"\n");
        let search = Settings::load_from(&path).search;
        assert_eq!(search.glob_scope, GlobScopeChoice::RelativePath);
        assert_eq!(search.result_cap, 100_000);
    }

    #[test]
    fn search_result_cap_has_a_floor() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        write(&path, "[search]\nresult_cap = 3\n");
        assert_eq!(Settings::load_from(&path).search.result_cap, MIN_RESULT_CAP);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Settings::load_from(&dir.path().join("nope.toml")),
            Settings::default()
        );
    }

    #[test]
    fn corrupt_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        write(&path, "show_hidden = [not toml");
        assert_eq!(Settings::load_from(&path), Settings::default());
    }

    #[test]
    fn unknown_and_missing_fields_are_tolerated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        write(
            &path,
            "show_hidden = true\nfuture_option = 42\ntheme = \"light\"\n",
        );
        let loaded = Settings::load_from(&path);
        assert!(loaded.show_hidden);
        assert_eq!(loaded.theme, "nord-light");
        assert!(loaded.confirm_delete, "missing fields keep their defaults");
        assert!(loaded.use_trash);
        assert!(loaded.preload_subfolders);
        assert!(!loaded.show_preview);
    }

    #[test]
    fn save_creates_missing_directories_and_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a").join("b").join("settings.toml");
        Settings::default().save_to(&path).unwrap();
        let changed = Settings {
            show_hidden: true,
            ..Settings::default()
        };
        changed.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), changed);
    }

    #[test]
    fn file_without_new_keys_gets_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        write(&path, "show_hidden = true\ntheme = \"light\"\n");
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.font_family, None);
        assert_eq!(loaded.list_font_size, 13.5);
        assert_eq!(loaded.tree_font_size, 13.5);
        assert_eq!(loaded.folder_order, FolderOrder::Top);
    }

    #[test]
    fn font_sizes_are_clamped_on_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        write(&path, "list_font_size = 2.0\ntree_font_size = 99.0\n");
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.list_font_size, MIN_FONT_SIZE);
        assert_eq!(loaded.tree_font_size, MAX_FONT_SIZE);

        write(&path, "list_font_size = nan\ntree_font_size = 20.0\n");
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.list_font_size, Settings::default().list_font_size);
        assert_eq!(loaded.tree_font_size, 20.0);
    }

    #[test]
    fn icon_size_is_clamped_on_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        write(&path, "icon_size = 4\n");
        assert_eq!(Settings::load_from(&path).icon_size, MIN_ICON_SIZE);
        write(&path, "icon_size = 9000\n");
        assert_eq!(Settings::load_from(&path).icon_size, MAX_ICON_SIZE);
    }

    #[test]
    fn start_dir_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_path_buf();
        let cli = PathBuf::from("/cli/wins");
        let with_folder = Settings {
            start_folder: Some(folder.clone()),
            ..Settings::default()
        };
        assert_eq!(start_dir(Some(cli.clone()), &with_folder), cli);
        assert_eq!(start_dir(None, &with_folder), folder);

        let fallback = home_dir().unwrap_or_else(|| PathBuf::from("/"));
        assert_eq!(start_dir(None, &Settings::default()), fallback);
    }
}
