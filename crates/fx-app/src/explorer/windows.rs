use super::{Explorer, REVALIDATE_INTERVAL};
use crate::state::valid_size;
use crate::tab::Tab;
use crate::tab_groups::TabGroup;
use crate::tree::FolderTree;
use crate::view::DirView;
use fx_core::Location;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::Instant;

/// Identifies a window for the lifetime of the [`Explorer`]; never reused.
pub type WindowId = u64;

/// The per-window state: its own tabs, folder tree and preload cache.
/// Everything else (settings, clipboard, transfers, notices, job runner) is shared by all windows.
pub(super) struct Window {
    pub(super) id: WindowId,
    pub(super) tabs: Vec<Tab>,
    pub(super) active: usize,
    pub(super) groups: Vec<TabGroup>,
    pub(super) tree: FolderTree,
    /// Listings of the active folder's subfolders; only an optimistic first paint, a fresh load always follows.
    pub(super) preloaded: HashMap<PathBuf, DirView>,
    /// Bumped to cancel the running preload thread and to drop its in-flight results.
    pub(super) preload_gen: Arc<AtomicU64>,
    /// Folder whose subfolders the current preload covers; `None` once it was cancelled or never started.
    pub(super) preload_parent: Option<PathBuf>,
    /// The (tab id, generation) whose mtime check is running. A check for another tab or generation is not blocked,
    /// so a thread hung on a dead mount cannot disable revalidation after the user navigates away.
    pub(super) stat_in_flight: Option<(u64, u64)>,
    pub(super) next_tick: Instant,
    /// The inner size in logical points as the UI last reported it.
    pub(super) size: Option<[u32; 2]>,
}

impl Window {
    pub(super) fn new(id: WindowId) -> Self {
        Self {
            id,
            tabs: Vec::new(),
            active: 0,
            groups: Vec::new(),
            tree: FolderTree::default(),
            preloaded: HashMap::new(),
            preload_gen: Arc::new(AtomicU64::new(0)),
            preload_parent: None,
            stat_in_flight: None,
            next_tick: Instant::now() + REVALIDATE_INTERVAL,
            size: None,
        }
    }
}

/// Tab list edits that keep the `active` index and the group invariant right.
impl Window {
    pub(super) fn position(&self, tab: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id() == tab)
    }

    pub(super) fn has_group(&self, group: u64) -> bool {
        self.groups.iter().any(|g| g.id == group)
    }

    /// The positions of `group`'s members, if it has any.
    pub(super) fn span(&self, group: u64) -> Option<Range<usize>> {
        let member = |t: &Tab| t.group() == Some(group);
        let start = self.tabs.iter().position(member)?;
        let end = self.tabs.iter().rposition(member)? + 1;
        Some(start..end)
    }

    /// The gap nearest to `gap` where a tab of `group` keeps every group contiguous:
    /// inside or beside its own members, otherwise never between the members of another group.
    pub(super) fn fit_gap(&self, gap: usize, group: Option<u64>) -> usize {
        let gap = gap.min(self.tabs.len());
        match group.and_then(|g| self.span(g)) {
            Some(span) => gap.clamp(span.start, span.end),
            None => self.leave_group(gap),
        }
    }

    fn leave_group(&self, gap: usize) -> usize {
        let group_at = |i: usize| self.tabs.get(i).and_then(Tab::group);
        match group_at(gap) {
            Some(g) if gap > 0 && group_at(gap - 1) == Some(g) => {
                self.span(g).map_or(gap, |span| span.end)
            }
            _ => gap,
        }
    }

    /// Takes tab `index` out; the same tab stays active unless it was the one taken.
    pub(super) fn detach(&mut self, index: usize) -> Tab {
        let tab = self.tabs.remove(index);
        if index < self.active {
            self.active -= 1;
        } else if index == self.active {
            self.active = self.successor(index);
        }
        tab
    }

    /// The tab to activate once the one at `gap` is gone: the nearest visible one, to the right first.
    fn successor(&self, gap: usize) -> usize {
        let shown = |&i: &usize| !self.collapsed(self.tabs[i].group());
        let right = (gap..self.tabs.len()).find(shown);
        right
            .or_else(|| (0..gap).rev().find(shown))
            .unwrap_or_else(|| gap.min(self.tabs.len().saturating_sub(1)))
    }

    fn collapsed(&self, group: Option<u64>) -> bool {
        self.groups
            .iter()
            .any(|g| Some(g.id) == group && g.collapsed)
    }

    /// Makes tab `id` active, if it is here.
    pub(super) fn focus(&mut self, id: u64) {
        if let Some(index) = self.position(id) {
            self.active = index;
        }
    }

    /// Moves tab `index` into `group`, as near as that allows to the gap `gap` counted without it.
    /// The active tab stays the same.
    pub(super) fn relocate(&mut self, index: usize, gap: usize, group: Option<u64>) {
        let active = self.tabs[self.active].id();
        let mut tab = self.tabs.remove(index);
        tab.set_group(group);
        let at = self.fit_gap(gap, group);
        self.tabs.insert(at, tab);
        self.focus(active);
    }

    /// Drops the groups that lost their last member.
    pub(super) fn prune_groups(&mut self) {
        let tabs = &self.tabs;
        self.groups
            .retain(|g| tabs.iter().any(|t| t.group() == Some(g.id)));
    }
}

impl Explorer {
    pub(super) fn win(&self) -> &Window {
        &self.windows[self.current]
    }

    pub(super) fn win_mut(&mut self) -> &mut Window {
        &mut self.windows[self.current]
    }

    /// Appends an empty window with a fresh id and returns its index.
    pub(super) fn push_window(&mut self) -> usize {
        let id = self.next_window_id;
        self.next_window_id += 1;
        self.windows.push(Window::new(id));
        self.windows.len() - 1
    }

    /// Opens a window with one tab at `path` and starts loading it. The current window does not change.
    pub fn open_window(&mut self, location: impl Into<Location>) -> WindowId {
        let index = self.push_window();
        self.push_tab(index, location.into());
        self.windows[index].id
    }

    /// The last remaining window is never closed. Unknown ids are ignored.
    pub fn close_window(&mut self, id: WindowId) {
        if self.windows.len() <= 1 {
            return;
        }
        let Some(index) = self.window_index(id) else {
            return;
        };
        let current_id = self.win().id;
        self.windows[index].cancel_preload();
        self.windows.remove(index);
        self.session_dirty = true;
        self.current = self
            .windows
            .iter()
            .position(|w| w.id == current_id)
            .unwrap_or(0);
    }

    pub(super) fn window_index(&self, id: WindowId) -> Option<usize> {
        self.windows.iter().position(|w| w.id == id)
    }

    /// The inner size window `id` had when it was last reported or saved.
    pub fn window_size(&self, id: WindowId) -> Option<[u32; 2]> {
        self.windows.iter().find(|w| w.id == id)?.size
    }

    /// Remembers the inner size of window `id` for the next start. Implausible sizes and unknown ids are ignored.
    pub fn set_window_size(&mut self, id: WindowId, size: [u32; 2]) {
        let Some(size) = valid_size(size) else {
            return;
        };
        let Some(window) = self.windows.iter_mut().find(|w| w.id == id) else {
            return;
        };
        if window.size != Some(size) {
            window.size = Some(size);
            self.session_dirty = true;
        }
    }

    /// The saved width of the folder sidebar, in logical points.
    pub fn sidebar_width(&self) -> Option<u32> {
        self.state.sidebar_width()
    }

    pub fn set_sidebar_width(&mut self, width: u32) {
        let width = Some(width);
        if self.state.sidebar_width != width {
            self.state.sidebar_width = width;
            self.session_dirty = true;
        }
    }

    /// All windows in creation order.
    pub fn window_ids(&self) -> Vec<WindowId> {
        self.windows.iter().map(|w| w.id).collect()
    }

    /// The active folder of window `id`, if that window exists.
    pub fn window_folder(&self, id: WindowId) -> Option<Location> {
        let w = self.windows.iter().find(|w| w.id == id)?;
        Some(w.tabs[w.active].location().clone())
    }

    /// The window the rest of the API acts on.
    pub fn window(&self) -> WindowId {
        self.win().id
    }

    /// Makes `id` the window the rest of the API acts on. Unknown ids are ignored.
    pub fn set_window(&mut self, id: WindowId) {
        if let Some(index) = self.window_index(id) {
            self.current = index;
        }
    }
}
