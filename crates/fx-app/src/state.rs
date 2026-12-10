//! Bookmarks and the last session as plain data, persisted as `state.toml` next to `settings.toml`.
//! A separate file keeps tab churn out of the settings file the user edits by hand.

use crate::settings::{config_dir, quarantine_corrupt, warn_no_config_dir, write_atomic};
use crate::tab_groups::{GroupColor, SavedGroup, or_default};
use fx_core::Location;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// A pinned folder. It stays in the list when the folder is missing or unmounted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub label: String,
    pub path: Location,
}

/// An open group: the `len` tabs of its window starting at tab `first`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupState {
    pub name: String,
    #[serde(deserialize_with = "or_default")]
    pub color: GroupColor,
    pub collapsed: bool,
    pub first: usize,
    pub len: usize,
}

/// Smallest and largest side, in logical points, that a saved window or sidebar may have.
/// A hand edit or a window manager glitch outside of it is ignored.
const MIN_SIDE: u32 = 100;
const MAX_SIDE: u32 = 16_384;

/// `size` if a window can sensibly have it.
pub(crate) fn valid_size(size: [u32; 2]) -> Option<[u32; 2]> {
    let sensible = size.iter().all(|side| (MIN_SIDE..=MAX_SIDE).contains(side));
    sensible.then_some(size)
}

/// The tabs and the inner size of one window.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub tabs: Vec<Location>,
    pub active_tab: usize,
    #[serde(deserialize_with = "valid_entries")]
    pub groups: Vec<GroupState>,
    #[serde(deserialize_with = "or_default")]
    pub size: Option<[u32; 2]>,
}

impl WindowState {
    /// Removes the tabs that cannot be written, keeping the active tab and the group ranges on theirs.
    fn drop_unstorable(&mut self) {
        let kept: Vec<bool> = self.tabs.iter().map(is_storable).collect();
        let kept_before = |end: usize| kept.iter().take(end).filter(|&&k| k).count();
        for group in &mut self.groups {
            let end = group.first.saturating_add(group.len);
            group.len = kept_before(end) - kept_before(group.first);
            group.first = kept_before(group.first);
        }
        self.groups.retain(|g| g.len > 0);
        let last = kept_before(kept.len()).saturating_sub(1);
        self.active_tab = kept_before(self.active_tab).min(last);
        self.tabs.retain(is_storable);
    }
}

/// Whether `location` can be written to the state file.
pub(crate) fn is_storable(location: &Location) -> bool {
    location
        .as_local()
        .is_none_or(|path| path.to_str().is_some())
}

/// More than the suggestions show, so that leaving out the current folder still fills the list.
const RECENT_MAX: usize = 20;

/// Everything persisted besides the settings. Windows are in creation order; the first is the root window.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub bookmarks: Vec<Bookmark>,
    pub windows: Vec<WindowState>,
    #[serde(deserialize_with = "valid_entries")]
    pub saved_groups: Vec<SavedGroup>,
    /// Folders the user visited, most recent first, without duplicates.
    #[serde(deserialize_with = "valid_entries")]
    pub recent: Vec<Location>,
    /// The inner size of the root window. Kept even when the session is not, so the window always reopens as it was left.
    #[serde(deserialize_with = "or_default")]
    pub window_size: Option<[u32; 2]>,
    /// The width of the folder sidebar, shared by all windows.
    #[serde(deserialize_with = "or_default")]
    pub sidebar_width: Option<u32>,
}

/// Drops the list entries that do not parse; see [`or_default`].
fn valid_entries<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let values: Vec<toml::Value> = or_default(deserializer)?;
    Ok(values
        .into_iter()
        .filter_map(|value| value.try_into().ok())
        .collect())
}

impl State {
    /// Loads from [`State::path`]. A missing or unreadable file yields the default; a corrupt one is moved to `state.toml.corrupt` first.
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
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|err| {
                quarantine_corrupt(path, &err);
                Self::default()
            }),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                log::warn!("cannot read state {}: {err}", path.display());
                Self::default()
            }
        }
    }

    /// Atomic like [`Settings::save_to`](crate::Settings::save_to).
    /// Paths that are not UTF-8 are left out, since TOML cannot hold them.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string_pretty(&self.storable()).map_err(io::Error::other)?;
        write_atomic(path, &text)
    }

    pub fn root_window_size(&self) -> Option<[u32; 2]> {
        self.window_size.and_then(valid_size)
    }

    pub fn sidebar_width(&self) -> Option<u32> {
        self.sidebar_width
            .filter(|width| (MIN_SIDE..=MAX_SIDE).contains(width))
    }

    /// Moves `path` to the front of the recent folders. False if it already was there.
    pub(crate) fn remember_folder(&mut self, location: impl Into<Location>) -> bool {
        let location = location.into();
        if self.recent.first() == Some(&location) {
            return false;
        }
        self.recent.retain(|known| *known != location);
        self.recent.insert(0, location);
        self.recent.truncate(RECENT_MAX);
        true
    }

    fn storable(&self) -> Self {
        let mut state = self.clone();
        state.recent.retain(is_storable);
        state.bookmarks.retain(|b| is_storable(&b.path));
        state
            .windows
            .iter_mut()
            .for_each(WindowState::drop_unstorable);
        state.windows.retain(|w| !w.tabs.is_empty());
        for group in &mut state.saved_groups {
            group.tabs.retain(is_storable);
        }
        state.saved_groups.retain(|g| !g.tabs.is_empty());
        state
    }

    /// The recent folders on this machine, newest first.
    pub(crate) fn recent_local(&self) -> Vec<PathBuf> {
        let local = self.recent.iter().filter_map(Location::as_local);
        local.map(Path::to_path_buf).collect()
    }

    /// `<config dir>/fx/state.toml`, or `None` when the platform has no config directory.
    pub fn path() -> Option<PathBuf> {
        config_dir().map(|dir| dir.join("fx").join("state.toml"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn local(path: &str) -> Location {
        Location::Local(PathBuf::from(path))
    }

    fn sample() -> State {
        State {
            bookmarks: vec![Bookmark {
                label: "Project".to_owned(),
                path: local("/home/me/src/project"),
            }],
            windows: vec![
                WindowState {
                    tabs: vec![local("/home/me/src"), local("/mnt/data")],
                    active_tab: 1,
                    groups: vec![GroupState {
                        name: "Work".to_owned(),
                        color: GroupColor::Purple,
                        collapsed: true,
                        first: 1,
                        len: 1,
                    }],
                    size: None,
                },
                WindowState {
                    tabs: vec![local("/tmp")],
                    active_tab: 0,
                    groups: Vec::new(),
                    size: Some([900, 600]),
                },
            ],
            saved_groups: vec![SavedGroup {
                name: "Later".to_owned(),
                color: GroupColor::Red,
                tabs: vec![local("/srv")],
            }],
            recent: vec![local("/home/me/src"), local("/tmp")],
            window_size: Some([1200, 750]),
            sidebar_width: Some(310),
        }
    }

    #[test]
    fn implausible_sizes_are_ignored() {
        let state = State {
            window_size: Some([0, 750]),
            sidebar_width: Some(u32::MAX),
            ..State::default()
        };
        assert_eq!(
            (state.root_window_size(), state.sidebar_width()),
            (None, None)
        );

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.toml");
        fs::write(&path, "window_size = \"wide\"\nsidebar_width = -4\n").unwrap();
        let loaded = State::load_from(&path);
        assert_eq!((loaded.window_size, loaded.sidebar_width), (None, None));
    }

    #[test]
    fn recent_folders_are_deduplicated_newest_first_and_capped() {
        let mut state = State::default();
        for i in 0..RECENT_MAX + 5 {
            assert!(state.remember_folder(PathBuf::from(format!("/f{i}"))));
        }
        assert_eq!(state.recent.len(), RECENT_MAX);
        assert_eq!(state.recent[0], PathBuf::from("/f24"));

        assert!(state.remember_folder(PathBuf::from("/f10")));
        assert!(!state.remember_folder(PathBuf::from("/f10")));
        assert_eq!(state.recent.len(), RECENT_MAX);
        assert_eq!(
            state.recent[..2],
            [PathBuf::from("/f10"), PathBuf::from("/f24")]
        );
    }

    #[test]
    fn old_files_have_no_recent_folders_and_bad_entries_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.toml");
        fs::write(&path, "[[bookmarks]]\nlabel = \"a\"\npath = \"/a\"\n").unwrap();
        let old = State::load_from(&path);
        assert_eq!((old.bookmarks.len(), old.recent.len()), (1, 0));

        fs::write(&path, "recent = [\"/a\", 7, \"/b\"]\n").unwrap();
        let loaded = State::load_from(&path).recent;
        assert_eq!(loaded, [PathBuf::from("/a"), PathBuf::from("/b")]);

        fs::write(&path, "recent = 3\n").unwrap();
        assert!(State::load_from(&path).recent.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn recent_folders_that_are_not_utf8_are_not_written() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.toml");
        let mut state = State::default();
        state.remember_folder(PathBuf::from("/ok"));
        state.remember_folder(PathBuf::from(std::ffi::OsStr::from_bytes(b"/\xff")));
        state.save_to(&path).unwrap();
        assert_eq!(State::load_from(&path).recent, [PathBuf::from("/ok")]);
    }

    #[test]
    fn roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fx").join("state.toml");
        sample().save_to(&path).unwrap();
        assert_eq!(State::load_from(&path), sample());
    }

    #[test]
    fn missing_file_gives_default() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            State::load_from(&dir.path().join("state.toml")),
            State::default()
        );
    }

    #[test]
    fn corrupt_file_gives_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.toml");
        fs::write(&path, "[[bookmarks]\nlabel = ").unwrap();
        assert_eq!(State::load_from(&path), State::default());
    }

    #[test]
    fn unknown_and_missing_fields_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.toml");
        fs::write(
            &path,
            "future = 1\n[[windows]]\ntabs = [\"/a\"]\nzoom = 2\n[[bookmarks]]\nlabel = \"x\"\npath = \"/x\"\ncolor = \"red\"\n",
        )
        .unwrap();
        let state = State::load_from(&path);
        assert_eq!(state.bookmarks.len(), 1);
        assert_eq!(state.windows[0].tabs, [PathBuf::from("/a")]);
        assert_eq!(state.windows[0].active_tab, 0);
    }

    #[test]
    fn a_thousand_bookmarks_parse_fast() {
        let state = State {
            bookmarks: (0..1000)
                .map(|i| Bookmark {
                    label: format!("Folder {i}"),
                    path: local(&format!("/mnt/data/projects/folder-{i}")),
                })
                .collect(),
            ..State::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.toml");
        state.save_to(&path).unwrap();
        let start = Instant::now();
        let loaded = State::load_from(&path);
        assert!(start.elapsed() < Duration::from_millis(200));
        assert_eq!(loaded.bookmarks.len(), 1000);
    }
}
