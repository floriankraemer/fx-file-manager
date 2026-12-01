//! Group membership and editing. Every operation leaves each group contiguous and non-empty.

use super::{Explorer, Window, WindowId};
use crate::state::{GroupState, is_storable};
use crate::tab::Tab;
use crate::tab_groups::{GroupColor, SavedGroup, TabGroup};
use std::path::Path;

/// Where a tab was before `create_group` took it, so that cancelling can put it back.
pub(super) struct Origin {
    tab: u64,
    window: WindowId,
    index: usize,
    group: Option<TabGroup>,
}

impl Explorer {
    /// The current window's groups, in no particular order; see [`Tab::group`](crate::Tab::group) for membership.
    pub fn groups(&self) -> &[TabGroup] {
        &self.win().groups
    }

    /// True for a member of a collapsed group, unless it is the active tab.
    pub fn tab_hidden(&self, index: usize) -> bool {
        let w = self.win();
        let Some(group) = w.tabs.get(index).and_then(|t| t.group()) else {
            return false;
        };
        index != w.active && w.groups.iter().any(|g| g.id == group && g.collapsed)
    }

    /// Puts tab `tab` alone into a new unnamed group, leaving any group it was in.
    /// Returns the group's id, or `None` for an unknown tab.
    pub fn create_group(&mut self, tab: u64) -> Option<u64> {
        let (w, index) = self.find_tab(tab)?;
        let color = self.unused_color(w);
        let window = &self.windows[w];
        let previous = window.tabs[index].group();
        let origin = Origin {
            tab,
            window: window.id,
            index,
            group: window
                .groups
                .iter()
                .find(|g| Some(g.id) == previous)
                .cloned(),
        };
        let id = self.push_group(w, String::new(), color);
        self.group_origins.insert(id, origin);
        let window = &mut self.windows[w];
        window.relocate(index, index, Some(id));
        window.prune_groups();
        Some(id)
    }

    /// Undoes `create_group`: dissolves the group and puts its first tab back where it was,
    /// into its former group, which is revived if it went away.
    pub fn cancel_group(&mut self, group: u64) {
        self.ungroup(group);
        if let Some(origin) = self.group_origins.remove(&group) {
            self.restore_origin(origin);
        }
    }

    fn restore_origin(&mut self, origin: Origin) {
        let Some((w, index)) = self.find_tab(origin.tab) else {
            return;
        };
        if self.windows[w].id != origin.window {
            return;
        }
        let former = origin.group.as_ref().map(|g| g.id);
        // The former group may have left for another window; it is not copied back.
        if former
            .and_then(|g| self.group_window(g))
            .is_some_and(|other| other != w)
        {
            return;
        }
        let window = &mut self.windows[w];
        if let Some(record) = origin.group.filter(|g| !window.has_group(g.id)) {
            window.groups.push(record);
        }
        window.relocate(index, origin.index, former);
    }

    /// Groups `tab` with the ungrouped tab `onto`, as dropping the one on the other does:
    /// `tab` moves right behind `onto`, from another window if need be, and becomes active.
    pub fn group_tabs(&mut self, tab: u64, onto: u64) -> Option<u64> {
        let (w, index) = self.find_tab(onto)?;
        let grouped = self.windows[w].tabs[index].group().is_some();
        if tab == onto || grouped || self.find_tab(tab).is_none() {
            return None;
        }
        let group = self.create_group(onto)?;
        self.move_tab(tab, self.windows[w].id, index + 1, Some(group));
        Some(group)
    }

    /// Moves a tab to the end of a group of the same window. Anything else is ignored.
    pub fn add_to_group(&mut self, tab: u64, group: u64) {
        let Some((w, index)) = self.find_tab(tab) else {
            return;
        };
        let window = &mut self.windows[w];
        let Some(span) = window.span(group) else {
            return;
        };
        if window.tabs[index].group() == Some(group) {
            return;
        }
        // The end of the group shifts left when the tab is taken from before it.
        window.relocate(index, span.end - usize::from(index < span.end), Some(group));
        window.prune_groups();
        self.session_dirty = true;
    }

    /// Takes a tab out of its group and puts it right behind the group.
    pub fn remove_from_group(&mut self, tab: u64) {
        let Some((w, index)) = self.find_tab(tab) else {
            return;
        };
        let window = &mut self.windows[w];
        let Some(span) = window.tabs[index].group().and_then(|g| window.span(g)) else {
            return;
        };
        window.relocate(index, span.end - 1, None);
        window.prune_groups();
        self.session_dirty = true;
    }

    pub fn rename_group(&mut self, group: u64, name: String) {
        self.edit_group(group, |g| g.name = name);
    }

    pub fn set_group_color(&mut self, group: u64, color: GroupColor) {
        self.edit_group(group, |g| g.color = color);
    }

    pub fn toggle_group_collapsed(&mut self, group: u64) {
        self.edit_group(group, |g| g.collapsed = !g.collapsed);
    }

    /// Dissolves the group; its tabs stay where they are.
    pub fn ungroup(&mut self, group: u64) {
        let Some(w) = self.group_window(group) else {
            return;
        };
        let window = &mut self.windows[w];
        for tab in window.tabs.iter_mut().filter(|t| t.group() == Some(group)) {
            tab.set_group(None);
        }
        window.prune_groups();
        self.session_dirty = true;
    }

    /// Closes the group with all its tabs. A window that would be left empty gets a fresh tab first.
    pub fn delete_group(&mut self, group: u64) {
        if let Some(w) = self.group_window(group) {
            self.close_members(w, group, |_| true);
        }
    }

    /// Closes the members of `group` in window `w` that `closes` picks.
    fn close_members(&mut self, w: usize, group: u64, closes: impl Fn(&Tab) -> bool) {
        let doomed = |t: &Tab| t.group() == Some(group) && closes(t);
        let window = &self.windows[w];
        if window.tabs.iter().all(doomed) {
            let path = window.tabs[window.active].path().to_path_buf();
            self.add_tab(w, path);
        }
        while let Some(index) = self.windows[w].tabs.iter().position(doomed) {
            self.take_tab(w, index);
        }
        self.windows[w].prune_groups();
        self.ensure_loaded(w);
    }

    /// Opens an active tab at the end of the group, on the folder its window shows.
    pub fn new_tab_in_group(&mut self, group: u64) {
        let Some(w) = self.group_window(group) else {
            return;
        };
        let window = &self.windows[w];
        let path = window.tabs[window.active].path().to_path_buf();
        let index = self.add_tab(w, path);
        let window = &mut self.windows[w];
        window.tabs[index].expect_visit();
        let end = window.span(group).map_or(index, |span| span.end);
        window.relocate(index, end, Some(group));
        self.ensure_loaded(w);
    }

    /// The closed groups that can be reopened, oldest first.
    pub fn saved_groups(&self) -> &[SavedGroup] {
        &self.state.saved_groups
    }

    /// Like [`Explorer::delete_group`], but remembers the group's name, color and folders.
    /// A tab whose folder cannot be saved stays open in the group.
    pub fn save_and_close_group(&mut self, group: u64) {
        let Some(w) = self.group_window(group) else {
            return;
        };
        let window = &self.windows[w];
        let Some(record) = window.groups.iter().find(|g| g.id == group) else {
            return;
        };
        let members = window.tabs.iter().filter(|t| t.group() == Some(group));
        let saved = SavedGroup {
            name: record.name.clone(),
            color: record.color,
            tabs: members
                .map(Tab::path)
                .filter(|path| is_storable(path))
                .map(Path::to_path_buf)
                .collect(),
        };
        if saved.tabs.is_empty() {
            return;
        }
        self.state.saved_groups.push(saved);
        self.close_members(w, group, |tab| is_storable(tab.path()));
    }

    /// Opens saved group `index` at the end of the current window, activates its first tab
    /// and forgets the saved copy. Out-of-range indices are ignored.
    pub fn reopen_saved_group(&mut self, index: usize) {
        if index >= self.state.saved_groups.len() {
            return;
        }
        let saved = self.state.saved_groups.remove(index);
        let w = self.current;
        let first = self.windows[w].tabs.len();
        let group = self.push_group(w, saved.name, saved.color);
        for path in saved.tabs {
            let at = self.add_tab(w, path);
            self.windows[w].tabs[at].set_group(Some(group));
        }
        self.windows[w].active = first;
        self.ensure_loaded(w);
    }

    pub fn delete_saved_group(&mut self, index: usize) {
        if index >= self.state.saved_groups.len() {
            return;
        }
        self.state.saved_groups.remove(index);
        self.session_dirty = true;
    }

    /// Moves a whole group into the gap before position `gap` of window `to`, never into another group.
    /// An active member stays active; otherwise window `to` keeps its active tab.
    /// A window left without tabs is closed. Unknown ids are ignored.
    pub fn move_group(&mut self, group: u64, to: WindowId, gap: usize) {
        let (Some(from), Some(target)) = (self.group_window(group), self.window_index(to)) else {
            return;
        };
        let source = &self.windows[from];
        let carried = source.tabs[source.active].id();
        let kept = self.windows[target].tabs.get(self.windows[target].active);
        let kept = kept.map(|t| t.id());
        // Taking the members out shifts the gaps behind them to the left.
        let ahead = if from == target {
            let before = source.tabs.iter().take(gap);
            before.filter(|t| t.group() == Some(group)).count()
        } else {
            0
        };
        let (record, members) = self.take_group(from, group);
        let moved_active = members.iter().any(|t| t.id() == carried);
        let focus = if moved_active { Some(carried) } else { kept };
        let window = &mut self.windows[target];
        let at = window.fit_gap(gap.min(window.tabs.len() + ahead) - ahead, None);
        window.tabs.splice(at..at, members);
        window.groups.extend(record);
        if let Some(tab) = focus {
            window.focus(tab);
        }
        self.ensure_loaded(target);
        self.settle_source(from);
    }

    /// Moves a group into a window of its own and returns that window's id.
    /// The current window does not change unless it is left without tabs.
    pub fn move_group_to_new_window(&mut self, group: u64) -> Option<WindowId> {
        self.group_window(group)?;
        let w = self.push_window();
        let window = self.windows[w].id;
        self.move_group(group, window, 0);
        Some(window)
    }

    /// Detaches a group and its tabs from window `w`.
    fn take_group(&mut self, w: usize, group: u64) -> (Option<TabGroup>, Vec<Tab>) {
        let mut members = Vec::new();
        while let Some(span) = self.windows[w].span(group) {
            members.push(self.take_tab(w, span.start));
        }
        let groups = &mut self.windows[w].groups;
        let record = groups.iter().position(|g| g.id == group);
        (record.map(|i| groups.remove(i)), members)
    }

    /// Reopens saved groups over window `w`'s restored tabs.
    /// An entry that is empty, out of range or overlaps an earlier one is dropped.
    pub(super) fn restore_groups(&mut self, w: usize, saved: Vec<GroupState>) {
        for state in saved {
            self.restore_group(w, state);
        }
    }

    fn restore_group(&mut self, w: usize, state: GroupState) {
        let range = state.first..state.first.saturating_add(state.len);
        let free = |tabs: &[Tab]| !tabs.is_empty() && tabs.iter().all(|t| t.group().is_none());
        if !self.windows[w].tabs.get(range.clone()).is_some_and(free) {
            return;
        }
        let id = self.push_group(w, state.name, state.color);
        let window = &mut self.windows[w];
        for tab in &mut window.tabs[range] {
            tab.set_group(Some(id));
        }
        if let Some(group) = window.groups.last_mut() {
            group.collapsed = state.collapsed;
        }
    }

    /// Registers a group in window `w`; the caller must give it a member.
    fn push_group(&mut self, w: usize, name: String, color: GroupColor) -> u64 {
        let id = self.next_group_id;
        self.next_group_id += 1;
        self.windows[w].groups.push(TabGroup {
            id,
            name,
            color,
            collapsed: false,
        });
        self.session_dirty = true;
        id
    }

    fn unused_color(&self, w: usize) -> GroupColor {
        let groups = &self.windows[w].groups;
        GroupColor::ALL
            .into_iter()
            .find(|&color| groups.iter().all(|g| g.color != color))
            .unwrap_or(GroupColor::Blue)
    }

    /// The index of the window holding `group`.
    fn group_window(&self, group: u64) -> Option<usize> {
        self.windows.iter().position(|w| w.has_group(group))
    }

    fn edit_group(&mut self, group: u64, edit: impl FnOnce(&mut TabGroup)) {
        let mut groups = self.windows.iter_mut().flat_map(|w| &mut w.groups);
        let Some(found) = groups.find(|g| g.id == group) else {
            return;
        };
        edit(found);
        self.session_dirty = true;
    }
}

impl Window {
    /// The groups as persisted, in tab order.
    pub(super) fn group_states(&self) -> Vec<GroupState> {
        let mut states: Vec<_> = self
            .groups
            .iter()
            .filter_map(|group| {
                let span = self.span(group.id)?;
                Some(GroupState {
                    name: group.name.clone(),
                    color: group.color,
                    collapsed: group.collapsed,
                    first: span.start,
                    len: span.len(),
                })
            })
            .collect();
        states.sort_by_key(|state| state.first);
        states
    }
}
