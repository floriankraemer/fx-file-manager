//! What the user did to the strip; applied after it is drawn.

use super::editor;
use crate::action::Action;
use eframe::egui::Context;
use fx_app::Explorer;

pub enum Intent {
    Activate(usize),
    Close(usize),
    NewTab,
    ToggleCollapsed(u64),
    /// Put this tab into a new group.
    NewGroup(u64),
    AddToGroup {
        tab: u64,
        group: u64,
    },
    RemoveFromGroup(u64),
    MoveToNewWindow(u64),
    EditGroup(u64),
    /// Reopen the saved group at this index.
    Reopen(usize),
    DeleteSaved(usize),
}

/// Puts `tab` of the current window into a new group and opens its editor.
pub fn new_group(ctx: &Context, explorer: &mut Explorer, tab: u64) {
    if let Some(group) = explorer.create_group(tab) {
        editor::open(ctx, explorer.window(), group, true);
    }
}

pub fn apply(ctx: &Context, explorer: &mut Explorer, intent: Intent, actions: &mut Vec<Action>) {
    match intent {
        Intent::Activate(index) => explorer.set_active(index),
        Intent::Close(index) => explorer.close_tab(index),
        Intent::NewTab => explorer.new_tab(explorer.active().path().to_path_buf()),
        Intent::ToggleCollapsed(group) => explorer.toggle_group_collapsed(group),
        Intent::NewGroup(tab) => new_group(ctx, explorer, tab),
        Intent::AddToGroup { tab, group } => explorer.add_to_group(tab, group),
        Intent::RemoveFromGroup(tab) => explorer.remove_from_group(tab),
        Intent::MoveToNewWindow(tab) => actions.push(Action::MoveTabToNewWindow(tab)),
        Intent::EditGroup(group) => editor::open(ctx, explorer.window(), group, false),
        Intent::Reopen(index) => explorer.reopen_saved_group(index),
        Intent::DeleteSaved(index) => explorer.delete_saved_group(index),
    }
}
