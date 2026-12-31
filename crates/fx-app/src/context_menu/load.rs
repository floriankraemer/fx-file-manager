//! The resolved entry list: those of `settings.toml` followed by the drop-ins in `context-menu.d`.

use super::model::{MenuEntry, StoredEntry, stored_entries};
use super::problem::Problem;
use crate::i18n::tr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const DROP_IN_DIR: &str = "context-menu.d";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedEntry {
    pub entry: MenuEntry,
    /// File name of the drop-in it came from; `None` for `settings.toml`.
    pub drop_in: Option<String>,
}

/// Something that was skipped while loading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub file: String,
    /// 1-based position in the file; `None` when the whole file is unreadable.
    pub entry: Option<usize>,
    pub problem: Problem,
}

impl Warning {
    /// File, position and reason in the current language.
    pub fn message(&self) -> String {
        let reason = self.problem.message();
        let file = ("file", self.file.as_str());
        match self.entry {
            Some(n) => tr(
                "context_menu.warning_entry",
                &[file, ("n", &n.to_string()), ("reason", &reason)],
            ),
            None => tr("context_menu.warning_file", &[file, ("reason", &reason)]),
        }
    }
}

type Stamp = Vec<(PathBuf, Option<SystemTime>, u64)>;

/// A drop-in file as last read. One that does not parse keeps the entries it had.
#[derive(Debug)]
struct DropIn {
    file: String,
    stored: Vec<StoredEntry>,
    problem: Option<Problem>,
}

#[derive(Debug, Default)]
pub(crate) struct ContextMenu {
    entries: Vec<LoadedEntry>,
    warnings: Vec<Warning>,
    drop_ins: Vec<DropIn>,
    /// The files as last read, to notice changes.
    stamp: Stamp,
}

impl ContextMenu {
    pub(crate) fn load(settings_path: Option<&Path>, stored: &[StoredEntry]) -> Self {
        let mut menu = Self::default();
        if let Some(path) = settings_path {
            menu.stamp = stamp(path);
            menu.drop_ins = read_drop_ins(&path.with_file_name(DROP_IN_DIR), Vec::new());
        }
        menu.rebuild(stored);
        menu
    }

    pub(crate) fn entries(&self) -> &[LoadedEntry] {
        &self.entries
    }

    pub(crate) fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// Combines `stored` with the drop-ins read before; touches no file.
    pub(crate) fn rebuild(&mut self, stored: &[StoredEntry]) {
        self.entries.clear();
        self.warnings.clear();
        self.add("settings.toml", None, stored);
        let drop_ins = std::mem::take(&mut self.drop_ins);
        for drop_in in &drop_ins {
            self.add(&drop_in.file, Some(&drop_in.file), &drop_in.stored);
            if let Some(problem) = &drop_in.problem {
                self.warn(&drop_in.file, None, problem.clone());
            }
        }
        self.drop_ins = drop_ins;
    }

    /// Reads the files again if any changed. `stored` is replaced by the entries of the settings file,
    /// and kept when that file is missing or does not parse. Returns whether anything was read.
    pub(crate) fn reload_if_changed(
        &mut self,
        settings_path: &Path,
        stored: &mut Vec<StoredEntry>,
    ) -> bool {
        let current = stamp(settings_path);
        if current == self.stamp {
            return false;
        }
        let read = read_file(settings_path);
        if let Ok(Some(entries)) = &read {
            stored.clone_from(entries);
        }
        let dir = settings_path.with_file_name(DROP_IN_DIR);
        self.drop_ins = read_drop_ins(&dir, std::mem::take(&mut self.drop_ins));
        self.stamp = current;
        self.rebuild(stored);
        if let Err(problem) = read {
            self.warn("settings.toml", None, problem);
        }
        true
    }

    fn add(&mut self, file: &str, drop_in: Option<&String>, stored: &[StoredEntry]) {
        for (position, item) in stored.iter().enumerate() {
            if let Some(entry) = item.entry() {
                self.entries.push(LoadedEntry {
                    entry: entry.clone(),
                    drop_in: drop_in.cloned(),
                });
            }
            if let Some(problem) = item.problem() {
                self.warn(file, Some(position + 1), problem);
            }
        }
    }

    fn warn(&mut self, file: &str, entry: Option<usize>, problem: Problem) {
        log::warn!("context menu: {file}, entry {entry:?}: {problem}");
        self.warnings.push(Warning {
            file: file.to_owned(),
            entry,
            problem,
        });
    }
}

/// `None` for a missing file.
fn read_file(path: &Path) -> Result<Option<Vec<StoredEntry>>, Problem> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(Problem::Syntax(err.to_string())),
    };
    let mut table: toml::Table =
        toml::from_str(&text).map_err(|e| Problem::Syntax(e.message().to_owned()))?;
    let value = table.remove("context_menu");
    Ok(Some(value.map(stored_entries).unwrap_or_default()))
}

fn drop_in_paths(dir: &Path) -> Vec<PathBuf> {
    let Ok(found) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = found
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    paths.sort();
    paths
}

fn read_drop_ins(dir: &Path, previous: Vec<DropIn>) -> Vec<DropIn> {
    drop_in_paths(dir)
        .into_iter()
        .filter_map(|path| {
            let file = path.file_name()?.to_string_lossy().into_owned();
            Some(read_drop_in(&path, file, &previous))
        })
        .collect()
}

fn read_drop_in(path: &Path, file: String, previous: &[DropIn]) -> DropIn {
    let (stored, problem) = match read_file(path) {
        Ok(stored) => (stored.unwrap_or_default(), None),
        Err(problem) => {
            let kept = previous.iter().find(|drop_in| drop_in.file == file);
            (
                kept.map(|d| d.stored.clone()).unwrap_or_default(),
                Some(problem),
            )
        }
    };
    DropIn {
        file,
        stored,
        problem,
    }
}

fn stamp(settings_path: &Path) -> Stamp {
    let mut paths = drop_in_paths(&settings_path.with_file_name(DROP_IN_DIR));
    paths.push(settings_path.to_path_buf());
    paths
        .into_iter()
        .filter_map(|path| {
            let meta = fs::metadata(&path).ok()?;
            Some((path, meta.modified().ok(), meta.len()))
        })
        .collect()
}
