//! Tabs of the current window: opening, closing, switching, and history navigation.
//! Moving a tab works across windows.

use super::{Explorer, WindowId, absolute};
use crate::tab::Tab;
use fx_core::Location;

impl Explorer {
    pub fn tabs(&self) -> &[Tab] {
        &self.win().tabs
    }

    pub fn active_index(&self) -> usize {
        self.win().active
    }

    pub fn active(&self) -> &Tab {
        let w = self.win();
        &w.tabs[w.active]
    }

    pub fn active_mut(&mut self) -> &mut Tab {
        let w = self.win_mut();
        &mut w.tabs[w.active]
    }

    /// Out-of-range indices are ignored.
    pub fn set_active(&mut self, index: usize) {
        let w = self.win_mut();
        if index >= w.tabs.len() {
            return;
        }
        w.active = index;
        self.session_dirty = true;
        self.ensure_loaded(self.current);
    }

    /// Switches `step` tabs to the right (negative: left), wrapping around and passing over hidden tabs.
    pub fn cycle_tab(&mut self, step: isize) {
        let active = self.active_index();
        // The active tab is never hidden, so it is always found.
        let shown: Vec<usize> = (0..self.tabs().len())
            .filter(|&i| !self.tab_hidden(i))
            .collect();
        let at = shown.iter().position(|&i| i == active).unwrap_or(0) as isize;
        self.set_active(shown[(at + step).rem_euclid(shown.len() as isize) as usize]);
    }

    /// Starts the first load of window `w`'s active tab if it was restored without one.
    pub(super) fn ensure_loaded(&mut self, w: usize) {
        let window = &self.windows[w];
        if window.tabs[window.active].generation() == 0 {
            self.start_passive_load(w, window.active);
        }
    }

    /// Opens a tab at `path`, makes it active and starts loading it.
    pub fn new_tab(&mut self, location: impl Into<Location>) {
        self.push_tab(self.current, location.into());
    }

    /// Appends an active tab to window `w` and starts loading it.
    pub(super) fn push_tab(&mut self, w: usize, location: Location) {
        let index = self.add_tab(w, location);
        self.start_visit(w, index);
    }

    /// Appends an active tab to window `w` without loading it. Its generation stays 0 until the first load.
    pub(super) fn add_tab(&mut self, w: usize, location: impl Into<Location>) -> usize {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let tab = Tab::new(
            id,
            absolute_location(location.into()),
            self.settings.show_hidden,
            self.settings.folder_order,
            self.settings.default_view,
        );
        let window = &mut self.windows[w];
        window.tabs.push(tab);
        window.active = window.tabs.len() - 1;
        window.active
    }

    /// The last remaining tab is never closed. Out-of-range indices are ignored.
    pub fn close_tab(&mut self, index: usize) {
        let w = self.win_mut();
        if w.tabs.len() <= 1 || index >= w.tabs.len() {
            return;
        }
        self.remove_tab(self.current, index);
    }

    /// Removes tab `index` of window `w`, which must not be its last tab.
    pub(super) fn remove_tab(&mut self, w: usize, index: usize) {
        self.take_tab(w, index);
        self.windows[w].prune_groups();
        self.ensure_loaded(w);
    }

    /// Detaches tab `index` of window `w`. The caller must prune the groups,
    /// and close a window left without tabs.
    pub(super) fn take_tab(&mut self, w: usize, index: usize) -> Tab {
        self.session_dirty = true;
        self.windows[w].detach(index)
    }

    /// Moves tab `id`, with its history and selection, into the gap before position `gap` of window `to`,
    /// as a member of `group` (`None`: ungrouped), and makes it that window's active tab.
    /// A `gap` that would split a group is moved to the nearest place that does not; a group
    /// that `to` does not have counts as `None`. A window that gives away its only tab is closed.
    /// Unknown ids are ignored; a `gap` past the end appends.
    pub fn move_tab(&mut self, id: u64, to: WindowId, gap: usize, group: Option<u64>) {
        let Some((from, index)) = self.find_tab(id) else {
            return;
        };
        let Some(target) = self.window_index(to) else {
            return;
        };
        let group = group.filter(|&g| self.windows[target].has_group(g));
        // Taking the tab out shifts every gap behind it one to the left.
        let gap = gap - usize::from(from == target && index < gap);
        let mut tab = self.take_tab(from, index);
        tab.set_group(group);
        let window = &mut self.windows[target];
        window.active = window.fit_gap(gap, group);
        window.tabs.insert(window.active, tab);
        self.windows[from].prune_groups();
        self.ensure_loaded(target);
        self.settle_source(from);
    }

    /// Moves tab `id` into a window of its own and returns that window's id.
    /// A window's only tab and unknown ids stay where they are.
    pub fn move_tab_to_new_window(&mut self, id: u64) -> Option<WindowId> {
        let (from, _) = self.find_tab(id)?;
        if self.windows[from].tabs.len() <= 1 {
            return None;
        }
        let w = self.push_window();
        let window = self.windows[w].id;
        self.move_tab(id, window, 0, None);
        Some(window)
    }

    pub(super) fn settle_source(&mut self, from: usize) {
        if self.windows[from].tabs.is_empty() {
            self.close_window(self.windows[from].id);
        } else {
            self.ensure_loaded(from);
        }
    }

    /// The window and tab index of tab `id`.
    pub(super) fn find_tab(&self, id: u64) -> Option<(usize, usize)> {
        self.windows
            .iter()
            .enumerate()
            .find_map(|(w, window)| Some((w, window.position(id)?)))
    }

    /// Navigates the active tab, recording history.
    pub fn navigate(&mut self, location: impl Into<Location>) {
        let index = self.win().active;
        self.win_mut().tabs[index].navigate_to(absolute_location(location.into()));
        self.start_visit(self.current, index);
    }

    pub fn back(&mut self) {
        let index = self.win().active;
        if self.win_mut().tabs[index].go_back() {
            self.start_visit(self.current, index);
        }
    }

    pub fn forward(&mut self) {
        let index = self.win().active;
        if self.win_mut().tabs[index].go_forward() {
            self.start_visit(self.current, index);
        }
    }

    pub fn up(&mut self) {
        let Some(parent) = self.active().location().parent() else {
            return;
        };
        self.navigate(parent);
    }

    pub fn refresh(&mut self) {
        let index = self.win().active;
        self.start_passive_load(self.current, index);
    }
}

fn absolute_location(location: Location) -> Location {
    match location {
        Location::Local(path) => Location::Local(absolute(path)),
        remote @ Location::Remote(_) => remote,
    }
}
