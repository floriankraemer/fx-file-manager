//! The state behind the bulk rename dialog: the rule chain, the scope, the metadata read so far and
//! the plan. Every input change marks the plan dirty and [`Session::poll`] recomputes it once, so a
//! frame that changed nothing does no work.

use super::template::union;
use super::{
    Chain, ChainError, CompiledChain, Counts, DirNames, Item, KindFilter, Meta, MetaCache,
    MetaLoader, MetaNeeds, Order, Plan, PlanOptions, ScopeWalker, Status, plan,
};
use crate::Explorer;
use crate::settings::{BulkRenameSettings, Preset};
use std::collections::HashSet;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;

type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    pub include_contents: bool,
    pub filter: KindFilter,
    pub restart_per_folder: bool,
    pub order: Order,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewTab {
    #[default]
    All,
    Changed,
    Problems,
}

pub struct Session {
    selection: Vec<Item>,
    base: PathBuf,
    show_hidden: bool,
    wake: Wake,
    chain: Chain,
    preset: Option<String>,
    scope: Scope,
    skipped: HashSet<PathBuf>,
    items: Vec<Item>,
    generation: u64,
    walker: Option<ScopeWalker>,
    truncated: bool,
    loader: Option<MetaLoader>,
    loaded: MetaNeeds,
    cache: MetaCache,
    compiled: Result<CompiledChain, ChainError>,
    names: DirNames,
    plan: Plan,
    counts: Counts,
    renamable: usize,
    changed: Vec<u32>,
    problems: Vec<u32>,
    recompile: bool,
    replan: bool,
}

impl Session {
    /// None inside an archive, which is read-only, or without a selection.
    pub fn open(explorer: &Explorer, wake: Wake) -> Option<Self> {
        let selection = explorer.selection_items();
        if selection.is_empty() || explorer.active_archive().is_some() {
            return None;
        }
        let settings = &explorer.settings().bulk_rename;
        let scope = Scope {
            include_contents: false,
            filter: KindFilter::Both,
            restart_per_folder: settings.restart_per_folder,
            order: settings.order,
        };
        let mut session = Self::new(selection, scope, settings.last.clone(), wake);
        session.base = explorer.active().path().to_path_buf();
        session.show_hidden = explorer.active().show_hidden();
        let base = session.base.clone();
        session.names.insert(base, explorer.listed_entry_names());
        session.restart_walk();
        session.poll();
        Some(session)
    }

    fn new(selection: Vec<Item>, scope: Scope, chain: Chain, wake: Wake) -> Self {
        let compiled = CompiledChain::new(&chain);
        Self {
            selection,
            base: PathBuf::new(),
            show_hidden: false,
            wake,
            chain,
            preset: None,
            scope,
            skipped: HashSet::new(),
            items: Vec::new(),
            generation: 0,
            walker: None,
            truncated: false,
            loader: None,
            loaded: MetaNeeds::default(),
            cache: MetaCache::new(),
            compiled,
            names: DirNames::new(),
            plan: Plan::default(),
            counts: Counts::default(),
            renamable: 0,
            changed: Vec::new(),
            problems: Vec::new(),
            recompile: true,
            replan: true,
        }
    }

    /// Takes in what the worker threads produced and recomputes the plan if any input changed.
    /// True when something visible changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = self.poll_walker() | self.poll_meta();
        if self.recompile {
            self.recompile();
        }
        if self.replan {
            self.replan();
            changed = true;
        }
        changed
    }

    fn poll_walker(&mut self) -> bool {
        let Some(walker) = &mut self.walker else {
            return false;
        };
        let Some(items) = walker.poll() else {
            return false;
        };
        self.truncated = walker.truncated();
        self.names.extend(walker.take_names());
        self.walker = None;
        self.items = items;
        self.generation += 1;
        self.load_missing();
        self.replan = true;
        true
    }

    fn poll_meta(&mut self) -> bool {
        let Some(loader) = &mut self.loader else {
            return false;
        };
        let merged = loader.poll(&mut self.cache);
        if loader.finished() {
            self.loader = None;
        }
        self.replan |= merged;
        merged
    }

    fn recompile(&mut self) {
        self.recompile = false;
        self.compiled = CompiledChain::new(&self.chain);
        self.ensure_needs();
        self.replan = true;
    }

    fn needs(&self) -> MetaNeeds {
        let chain = self
            .compiled
            .as_ref()
            .map_or_else(|_| MetaNeeds::default(), |c| c.needs());
        union(chain, self.scope.order.needs())
    }

    /// Reads again from scratch only when the cache lacks a group the chain or order now needs.
    fn ensure_needs(&mut self) {
        let needs = self.needs();
        if covers(self.loaded, needs) {
            return;
        }
        self.cache.clear();
        self.loaded = needs;
        self.load_missing();
    }

    fn load_missing(&mut self) {
        if !self.loaded.any() {
            self.loader = None;
            return;
        }
        let missing: Vec<PathBuf> = self
            .items
            .iter()
            .filter(|item| !self.cache.contains_key(&item.path))
            .map(|item| item.path.clone())
            .collect();
        self.loader = (!missing.is_empty())
            .then(|| MetaLoader::start(missing, self.loaded, self.wake.clone()));
    }

    fn restart_walk(&mut self) {
        self.walker = Some(ScopeWalker::start(
            self.selection.clone(),
            self.scope.include_contents,
            self.scope.filter,
            self.show_hidden,
            self.wake.clone(),
        ));
    }

    fn replan(&mut self) {
        self.replan = false;
        let opts = PlanOptions {
            order: self.scope.order,
            restart_per_folder: self.scope.restart_per_folder,
            skipped: mem::take(&mut self.skipped),
        };
        let names = &self.names;
        self.plan = match &self.compiled {
            Ok(chain) => plan(&self.items, chain, &opts, &self.cache, |path| {
                target_exists(names, path)
            }),
            Err(_) => Plan::bad_pattern(&self.items, &opts),
        };
        self.skipped = opts.skipped;
        self.index_plan();
    }

    fn index_plan(&mut self) {
        self.counts = self.plan.counts();
        self.changed.clear();
        self.problems.clear();
        self.renamable = 0;
        for (i, item) in self.plan.items.iter().enumerate() {
            let i = i as u32;
            if item.status.is_changed() {
                self.changed.push(i);
            }
            if item.status.is_problem() {
                self.problems.push(i);
            }
            self.renamable += usize::from(item.status == Status::Ok);
        }
    }

    /// Applies `edit` to the chain; it returns true when it changed something.
    pub fn edit_chain(&mut self, edit: impl FnOnce(&mut Chain) -> bool) {
        if edit(&mut self.chain) {
            self.preset = None;
            self.recompile = true;
        }
    }

    pub fn edit_scope(&mut self, edit: impl FnOnce(&mut Scope)) {
        let before = self.scope;
        edit(&mut self.scope);
        if self.scope == before {
            return;
        }
        let walk = (before.include_contents, before.filter)
            != (self.scope.include_contents, self.scope.filter);
        if walk {
            self.restart_walk();
        }
        if before.order != self.scope.order {
            self.ensure_needs();
        }
        self.replan = true;
    }

    /// Unticks or ticks the item at `index` of the plan.
    pub fn toggle_skip(&mut self, index: usize) {
        let Some(item) = self.items.get(index) else {
            return;
        };
        if !self.skipped.remove(&item.path) {
            self.skipped.insert(item.path.clone());
        }
        self.replan = true;
    }

    pub fn apply_preset(&mut self, preset: &Preset) {
        self.chain = preset.chain();
        self.preset = Some(preset.name.clone());
        self.recompile = true;
    }

    /// Marks the chain as saved under `name`.
    pub fn set_preset(&mut self, name: &str) {
        self.preset = Some(name.to_owned());
    }

    pub fn forget_preset(&mut self) {
        self.preset = None;
    }

    pub fn reset(&mut self) {
        self.chain = Chain::default();
        self.preset = None;
        self.recompile = true;
    }

    /// Writes what the dialog remembers into `settings`.
    pub fn store(&self, settings: &mut BulkRenameSettings) {
        settings.last = self.chain.clone();
        settings.order = self.scope.order;
        settings.restart_per_folder = self.scope.restart_per_folder;
    }

    pub fn chain(&self) -> &Chain {
        &self.chain
    }

    pub fn preset(&self) -> Option<&str> {
        self.preset.as_deref()
    }

    pub fn scope(&self) -> Scope {
        self.scope
    }

    pub fn error(&self) -> Option<&ChainError> {
        self.compiled.as_ref().err()
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Changes whenever the item list is replaced, which invalidates row indices kept by the caller.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// Entries found so far while the folder walk runs.
    pub fn walking(&self) -> Option<usize> {
        self.walker.as_ref().map(ScopeWalker::progress)
    }

    /// Metadata read so far and the number to read, while the read runs.
    pub fn reading(&self) -> Option<(usize, usize)> {
        self.loader.as_ref().map(MetaLoader::progress)
    }

    /// Items the rename would run for, once the walk and the metadata read are done.
    pub fn renamable(&self) -> usize {
        self.renamable
    }

    pub fn ready(&self) -> bool {
        self.walker.is_none() && self.error().is_none() && self.plan.ready()
    }

    pub fn renames(&self) -> Vec<(PathBuf, PathBuf)> {
        self.plan.renames()
    }

    pub fn row_count(&self, tab: PreviewTab) -> usize {
        match tab {
            PreviewTab::All => self.plan.items.len(),
            PreviewTab::Changed => self.changed.len(),
            PreviewTab::Problems => self.problems.len(),
        }
    }

    /// The plan index shown in row `row` of `tab`.
    pub fn row_at(&self, tab: PreviewTab, row: usize) -> usize {
        match tab {
            PreviewTab::All => row,
            PreviewTab::Changed => self.changed[row] as usize,
            PreviewTab::Problems => self.problems[row] as usize,
        }
    }

    pub fn meta(&self, path: &Path) -> Option<&Meta> {
        self.cache.get(path)
    }

    /// `path` relative to the folder the selection is in.
    pub fn relative<'a>(&self, path: &'a Path) -> &'a Path {
        path.strip_prefix(&self.base).unwrap_or(path)
    }
}

fn covers(have: MetaNeeds, need: MetaNeeds) -> bool {
    (have.dates || !need.dates) && (have.exif || !need.exif) && (have.id3 || !need.id3)
}

/// Looks the name up in a listing that was already read; only a folder nobody listed costs a stat.
/// The job checks again right before renaming, so a stale listing is safe.
fn target_exists(names: &DirNames, path: &Path) -> bool {
    let known = path
        .parent()
        .zip(path.file_name())
        .and_then(|(dir, name)| names.get(dir).map(|set| set.contains(name)));
    known.unwrap_or_else(|| path.exists())
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
