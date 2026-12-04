//! Collects the items of a bulk rename: the selection, optionally with the contents of the selected folders.

use super::Item;
use fx_core::{Listing, WalkControl, WalkOptions, WalkVisitor, natural_cmp};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io;
use std::mem;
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

/// Every name found in each walked folder, hidden ones included: they still block a target name.
pub type DirNames = HashMap<PathBuf, HashSet<OsString>>;

struct Child {
    name: OsString,
    is_dir: bool,
    hidden: bool,
}

type Children = Vec<Child>;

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
            .map(|e| Child {
                name: listing.name(e).to_owned(),
                is_dir: e.kind == fx_core::EntryKind::Dir,
                hidden: e.hidden,
            })
            .collect();
        let shown = children
            .iter()
            .filter(|c| self.show_hidden || !c.hidden)
            .count();
        let found = self.found.fetch_add(shown, Relaxed) + shown;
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
    result: Receiver<(Vec<Item>, DirNames)>,
    ready: Option<Vec<Item>>,
    names: DirNames,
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
            names: DirNames::new(),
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
            let walked = resolve(selection, filter, &collector, &truncated);
            if tx.send(walked).is_ok() {
                wake();
            }
        });
        walker
    }

    /// The complete item list, once, as soon as it is ready.
    pub fn poll(&mut self) -> Option<Vec<Item>> {
        if let Some(ready) = self.ready.take() {
            return Some(ready);
        }
        let (items, names) = self.result.try_recv().ok()?;
        self.names = names;
        Some(items)
    }

    /// Names per walked folder; filled once `poll` has returned the items.
    pub fn take_names(&mut self) -> DirNames {
        mem::take(&mut self.names)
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
) -> (Vec<Item>, DirNames) {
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
    let dirs = mem::take(&mut *collector.dirs.lock().unwrap_or_else(|p| p.into_inner()));
    let mut out = Vec::new();
    for item in &selection {
        if filter.keeps(item.is_dir) {
            out.push(item.clone());
        }
        if item.is_dir {
            let visible = Visible {
                dirs: &dirs,
                selected: &selected,
                filter,
                show_hidden: collector.show_hidden,
            };
            emit_children(&item.path, &visible, &mut out);
        }
    }
    out.truncate(MAX_ITEMS.max(selection.len()));
    (out, into_names(dirs))
}

fn into_names(dirs: HashMap<PathBuf, Children>) -> DirNames {
    dirs.into_iter()
        .map(|(dir, children)| (dir, children.into_iter().map(|c| c.name).collect()))
        .collect()
}

struct Visible<'a> {
    dirs: &'a HashMap<PathBuf, Children>,
    selected: &'a HashSet<&'a Path>,
    filter: KindFilter,
    show_hidden: bool,
}

fn emit_children(dir: &Path, visible: &Visible, out: &mut Vec<Item>) {
    let Some(children) = visible.dirs.get(dir) else {
        return;
    };
    let mut order: Vec<&Child> = children
        .iter()
        .filter(|c| visible.show_hidden || !c.hidden)
        .collect();
    order.sort_by(|a, b| natural_cmp(a.name.as_encoded_bytes(), b.name.as_encoded_bytes()));
    for child in order {
        let path = dir.join(&child.name);
        if visible.selected.contains(path.as_path()) {
            continue;
        }
        if out.len() >= MAX_ITEMS {
            return;
        }
        if visible.filter.keeps(child.is_dir) {
            out.push(Item {
                path: path.clone(),
                is_dir: child.is_dir,
            });
        }
        if child.is_dir {
            emit_children(&path, visible, out);
        }
    }
}
