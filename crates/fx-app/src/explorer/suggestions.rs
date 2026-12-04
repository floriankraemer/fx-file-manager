//! Path bar suggestions for one editing session: the folders being typed in are read in the background
//! and cached until the session ends.

use super::Explorer;
use crate::location::is_archive_folder;
use crate::path_input::{
    Folder, PathSuggestions, SuggestionCaption, rank, recent_rows, split, typed_path,
};
use crate::probe::timed;
use crate::tree::is_folder;
use fx_core::{
    ArchiveFormat, ArchiveLimits, Entry, EntryKind, ListOptions, Listing, Location, list_dir,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

pub(super) struct SuggestSession {
    /// Bumped when a session ends; listings started before are dropped.
    generation: u64,
    /// `None` while a folder is being read.
    pub(super) folders: HashMap<PathBuf, Option<Vec<Folder>>>,
    /// The latest answer, so asking every frame costs nothing until something changes.
    answer: Option<(Query, Arc<PathSuggestions>)>,
    tx: Sender<Listed>,
    rx: Receiver<Listed>,
}

#[derive(PartialEq, Eq)]
struct Query {
    typed: Option<String>,
    current: PathBuf,
    show_hidden: bool,
}

struct Listed {
    generation: u64,
    path: PathBuf,
    folders: Vec<Folder>,
}

impl Default for SuggestSession {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            generation: 0,
            folders: HashMap::new(),
            answer: None,
            tx,
            rx,
        }
    }
}

impl Explorer {
    /// Suggestions for the path bar of the active tab; `typed` is `None` until the user edits the text.
    /// Cheap to call every frame: the same `Arc` comes back until the answer may have changed.
    /// Folders are read in the background and arrive through [`Explorer::poll`].
    pub fn path_suggestions(&mut self, typed: Option<&str>) -> Arc<PathSuggestions> {
        let query = Query {
            typed: typed.map(str::to_owned),
            current: self.active().path().to_path_buf(),
            show_hidden: self.active().show_hidden(),
        };
        if let Some((asked, answer)) = &self.suggest.answer
            && *asked == query
        {
            return Arc::clone(answer);
        }
        let answer = Arc::new(self.suggest_for(&query));
        self.suggest.answer = Some((query, Arc::clone(&answer)));
        answer
    }

    /// Forgets the folders read for suggestions. Call when the path bar stops being edited.
    pub fn end_path_suggestions(&mut self) {
        self.suggest.generation += 1;
        self.suggest.folders.clear();
        self.suggest.answer = None;
    }

    /// Navigates to the path typed into the path bar, relative text counting from the active folder.
    /// Empty text is ignored.
    pub fn navigate_input(&mut self, typed: &str) {
        if let Ok(remote @ Location::Remote(_)) = Location::parse(typed) {
            return self.navigate(remote);
        }
        if let Some(path) = typed_path(typed, self.active().path()) {
            self.navigate(path);
        }
    }

    pub(super) fn record_recent(&mut self, folder: impl Into<Location>) {
        if self.state.remember_folder(folder) {
            self.session_dirty = true;
            self.suggest.answer = None;
        }
    }

    fn suggest_for(&mut self, query: &Query) -> PathSuggestions {
        let Some(typed) = &query.typed else {
            let rows = recent_rows(&self.state.recent_local(), &query.current);
            if rows.is_empty() {
                return self.suggest_in(query.current.clone(), "", query.show_hidden);
            }
            return PathSuggestions {
                caption: SuggestionCaption::Recent,
                rows,
                loading: false,
            };
        };
        let (parent, leaf) = split(typed, &query.current);
        self.suggest_in(parent, &leaf, query.show_hidden)
    }

    fn suggest_in(&mut self, parent: PathBuf, leaf: &str, show_hidden: bool) -> PathSuggestions {
        self.read_folder_once(&parent);
        let folders = self.suggest.folders.get(&parent).and_then(Option::as_ref);
        let loading = folders.is_none();
        let rows = folders.map_or_else(Vec::new, |folders| {
            rank(
                &parent,
                folders,
                leaf,
                show_hidden,
                &self.state.recent_local(),
            )
        });
        PathSuggestions {
            caption: SuggestionCaption::FolderIn(parent),
            rows,
            loading,
        }
    }

    fn read_folder_once(&mut self, path: &Path) {
        if self.suggest.folders.contains_key(path) {
            return;
        }
        self.suggest.folders.insert(path.to_path_buf(), None);
        let path = path.to_path_buf();
        let generation = self.suggest.generation;
        let limits = self.settings.archive.limits();
        let tx = self.suggest.tx.clone();
        let wake = Arc::clone(&self.wake);
        thread::spawn(move || {
            let read = || list_folders(&path, limits);
            let folders = timed("suggestion listing", path.display(), read);
            let _ = tx.send(Listed {
                generation,
                path,
                folders,
            });
            wake();
        });
    }

    /// Caches the folders read for the running session. Returns true if any arrived.
    pub(super) fn apply_suggestion_listings(&mut self) -> bool {
        let mut changed = false;
        while let Ok(listed) = self.suggest.rx.try_recv() {
            if listed.generation != self.suggest.generation {
                continue;
            }
            self.suggest
                .folders
                .insert(listed.path, Some(listed.folders));
            self.suggest.answer = None;
            changed = true;
        }
        changed
    }
}

/// The folders and browsable archives in `dir`; none if it cannot be read, as half-typed paths often cannot.
fn list_folders(dir: &Path, limits: ArchiveLimits) -> Vec<Folder> {
    let options = ListOptions {
        metadata: false,
        sort: false,
        archive_limits: limits,
        ..ListOptions::default()
    };
    let listing = match list_dir(dir, &options) {
        Ok(listed) => listed.listing,
        Err(err) => {
            log::debug!("no suggestions: {err}");
            return Vec::new();
        }
    };
    // Archives inside archives cannot be browsed.
    let archives = !is_archive_folder(dir);
    listing
        .entries
        .iter()
        .filter(|entry| {
            is_folder(dir, &listing, entry) || archives && is_archive(dir, &listing, entry)
        })
        .map(|entry| Folder {
            name: listing.name(entry).to_os_string(),
            hidden: entry.hidden,
        })
        .collect()
}

fn is_archive(dir: &Path, listing: &Listing, entry: &Entry) -> bool {
    let name = Path::new(listing.name(entry));
    if ArchiveFormat::from_path(name).is_none() {
        return false;
    }
    match entry.kind {
        EntryKind::File => true,
        EntryKind::Symlink => dir.join(name).is_file(),
        EntryKind::Dir | EntryKind::Other => false,
    }
}
