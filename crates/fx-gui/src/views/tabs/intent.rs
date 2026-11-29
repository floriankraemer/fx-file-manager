//! What the user did to the strip; applied after it is drawn.

use fx_app::Explorer;

pub enum Intent {
    Activate(usize),
    Close(usize),
    NewTab,
    ToggleCollapsed(u64),
}

pub fn apply(explorer: &mut Explorer, intent: Intent) {
    match intent {
        Intent::Activate(index) => explorer.set_active(index),
        Intent::Close(index) => explorer.close_tab(index),
        Intent::NewTab => explorer.new_tab(explorer.active().path().to_path_buf()),
        Intent::ToggleCollapsed(group) => explorer.toggle_group_collapsed(group),
    }
}
