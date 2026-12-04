//! Collects the items of a bulk rename: the selection, optionally with the contents of the selected folders.

use super::Item;
use fx_core::{Listing, WalkControl, WalkOptions, WalkVisitor, natural_cmp};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;

/// Entries beyond this are not listed; `ScopeWalker::truncated` says so.
const MAX_ITEMS: usize = 100_000;

type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KindFilter {
    Files,
    Folders,
    #[default]
    Both,
}

impl KindFilter {
    pub fn keeps(self, is_dir: bool) -> bool {
        match self {
            Self::Files => !is_dir,
            Self::Folders => is_dir,
            Self::Both => true,
        }
    }
}

/// Entries of one folder as the walk read them: name and whether it is a folder.
type Children = Vec<(OsString, bool)>;

#[derive(Default)]
struct Collector {
    dirs: Mutex<HashMap<PathBuf, Children>>,
    found: Arc<AtomicUsize>,
    show_hidden: bool,
    control: Arc<WalkControl>,
}

impl WalkVisitor for Collector {
    fn directory(&self, dir: &Path, listing: &Listing) {
        let children: Children = listing
            .entries
            .iter()
            .filter(|e| self.show_hidden || !e.hidden)
            .map(|e| {
                (
                    listing.name(e).to_owned(),
                    e.kind == fx_core::EntryKind::Dir,
                )
            })
            .collect();
        let found = self.found.fetch_add(children.len(), Relaxed) + children.len();
        if found >= MAX_ITEMS {
            self.control.cancel();
        }
        self.dirs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(dir.to_path_buf(), children);
    }

    fn unreadable(&self, _dir: &Path, _err: &io::Error) {}
}

/// Resolves the item list, on a worker thread when folder contents are included.
/// Dropping the walker cancels the walk.
pub struct ScopeWalker {
    result: Receiver<Vec<Item>>,
    ready: Option<Vec<Item>>,
    control: Arc<WalkControl>,
    found: Arc<AtomicUsize>,
    truncated: Arc<AtomicBool>,
}

impl ScopeWalker {
    pub fn start(
        selection: Vec<Item>,
        include_contents: bool,
        filter: KindFilter,
        show_hidden: bool,
        wake: Wake,
    ) -> Self {
        let (tx, result) = mpsc::channel();
        let control = Arc::new(WalkControl::default());
        let found = Arc::new(AtomicUsize::new(0));
        let truncated = Arc::new(AtomicBool::new(false));
        let mut walker = Self {
            result,
            ready: None,
            control: control.clone(),
            found: found.clone(),
            truncated: truncated.clone(),
        };
        if !include_contents {
            walker.ready = Some(
                selection
                    .into_iter()
                    .filter(|i| filter.keeps(i.is_dir))
                    .collect(),
            );
            return walker;
        }
        let collector = Collector {
            found,
            show_hidden,
            control,
            ..Collector::default()
        };
        thread::spawn(move || {
            let items = resolve(selection, filter, &collector, &truncated);
            if tx.send(items).is_ok() {
                wake();
            }
        });
        walker
    }

    /// The complete item list, once, as soon as it is ready.
    pub fn poll(&mut self) -> Option<Vec<Item>> {
        self.ready.take().or_else(|| self.result.try_recv().ok())
    }

    /// Entries found below the selected folders so far.
    pub fn progress(&self) -> usize {
        self.found.load(Relaxed)
    }

    /// True when the walk stopped at the item limit.
    pub fn truncated(&self) -> bool {
        self.truncated.load(Relaxed)
    }
}

impl Drop for ScopeWalker {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

fn resolve(
    selection: Vec<Item>,
    filter: KindFilter,
    collector: &Collector,
    truncated: &AtomicBool,
) -> Vec<Item> {
    for item in selection.iter().filter(|i| i.is_dir) {
        let _ = fx_core::walk_cancellable(
            &item.path,
            &WalkOptions::default(),
            &collector.control,
            collector,
        );
    }
    if collector.control.is_cancelled() {
        truncated.store(collector.found.load(Relaxed) >= MAX_ITEMS, Relaxed);
    }
    let selected: HashSet<&Path> = selection.iter().map(|i| i.path.as_path()).collect();
    let dirs = collector.dirs.lock().unwrap_or_else(|p| p.into_inner());
    let mut out = Vec::new();
    for item in &selection {
        if filter.keeps(item.is_dir) {
            out.push(item.clone());
        }
        if item.is_dir {
            emit_children(&item.path, &dirs, &selected, filter, &mut out);
        }
    }
    out.truncate(MAX_ITEMS.max(selection.len()));
    out
}

fn emit_children(
    dir: &Path,
    dirs: &HashMap<PathBuf, Children>,
    selected: &HashSet<&Path>,
    filter: KindFilter,
    out: &mut Vec<Item>,
) {
    let Some(children) = dirs.get(dir) else {
        return;
    };
    let mut order: Vec<&(OsString, bool)> = children.iter().collect();
    order.sort_by(|a, b| natural_cmp(a.0.as_encoded_bytes(), b.0.as_encoded_bytes()));
    for (name, is_dir) in order {
        let path = dir.join(name);
        if selected.contains(path.as_path()) {
            continue;
        }
        if out.len() >= MAX_ITEMS {
            return;
        }
        if filter.keeps(*is_dir) {
            out.push(Item {
                path: path.clone(),
                is_dir: *is_dir,
            });
        }
        if *is_dir {
            emit_children(&path, dirs, selected, filter, out);
        }
    }
}
