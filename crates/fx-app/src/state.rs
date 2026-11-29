//! Bookmarks and the last session as plain data, persisted as `state.toml` next to `settings.toml`.
//! A separate file keeps tab churn out of the settings file the user edits by hand.

use crate::settings::{config_dir, quarantine_corrupt, warn_no_config_dir, write_atomic};
use crate::tab_groups::{GroupColor, SavedGroup, or_default};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// A pinned folder. It stays in the list when the folder is missing or unmounted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub label: String,
    pub path: PathBuf,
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

/// The tabs of one window.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub tabs: Vec<PathBuf>,
    pub active_tab: usize,
    #[serde(deserialize_with = "valid_entries")]
    pub groups: Vec<GroupState>,
}

impl WindowState {
    /// Removes the tabs that cannot be written, keeping the active tab and the group ranges on theirs.
    fn drop_unstorable(&mut self) {
        let kept: Vec<bool> = self.tabs.iter().map(|path| is_storable(path)).collect();
        let kept_before = |end: usize| kept.iter().take(end).filter(|&&k| k).count();
        for group in &mut self.groups {
            let end = group.first.saturating_add(group.len);
            group.len = kept_before(end) - kept_before(group.first);
            group.first = kept_before(group.first);
        }
        self.groups.retain(|g| g.len > 0);
        let last = kept_before(kept.len()).saturating_sub(1);
        self.active_tab = kept_before(self.active_tab).min(last);
        self.tabs.retain(|path| is_storable(path));
    }
}

/// Whether `path` can be written to the state file.
pub(crate) fn is_storable(path: &Path) -> bool {
    path.to_str().is_some()
}

/// Everything persisted besides the settings. Windows are in creation order; the first is the root window.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub bookmarks: Vec<Bookmark>,
    pub windows: Vec<WindowState>,
    #[serde(deserialize_with = "valid_entries")]
    pub saved_groups: Vec<SavedGroup>,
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

    fn storable(&self) -> Self {
        let mut state = self.clone();
        state.bookmarks.retain(|b| is_storable(&b.path));
        state
            .windows
            .iter_mut()
            .for_each(WindowState::drop_unstorable);
        state.windows.retain(|w| !w.tabs.is_empty());
        for group in &mut state.saved_groups {
            group.tabs.retain(|path| is_storable(path));
        }
        state.saved_groups.retain(|g| !g.tabs.is_empty());
        state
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

    fn sample() -> State {
        State {
            bookmarks: vec![Bookmark {
                label: "Project".to_owned(),
                path: PathBuf::from("/home/me/src/project"),
            }],
            windows: vec![
                WindowState {
                    tabs: vec![PathBuf::from("/home/me/src"), PathBuf::from("/mnt/data")],
                    active_tab: 1,
                    groups: vec![GroupState {
                        name: "Work".to_owned(),
                        color: GroupColor::Purple,
                        collapsed: true,
                        first: 1,
                        len: 1,
                    }],
                },
                WindowState {
                    tabs: vec![PathBuf::from("/tmp")],
                    active_tab: 0,
                    groups: Vec::new(),
                },
            ],
            saved_groups: vec![SavedGroup {
                name: "Later".to_owned(),
                color: GroupColor::Red,
                tabs: vec![PathBuf::from("/srv")],
            }],
        }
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
                    path: PathBuf::from(format!("/mnt/data/projects/folder-{i}")),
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
