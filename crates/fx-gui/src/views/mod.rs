//! One module per screen region. Each renders `fx-app` state and calls its methods.

/// Space around the content of every window and dialog.
pub const CONTENT_PADDING: i8 = 12;

pub mod about;
pub mod banner;
pub mod bulk_rename;
pub mod commandbar;
pub mod compress;
pub mod connect;
pub mod dialogs;
mod disconnect;
pub mod dnd;
mod entries;
mod free_space;
pub mod grid;
pub mod icons;
mod machine_chip;
pub mod menu;
pub mod menubar;
pub mod modal;
#[cfg(any(windows, target_os = "macos"))]
pub mod native_drag;
#[cfg(windows)]
pub mod network_folder;
pub mod palette;
mod path_bar;
mod path_dropdown;
pub mod preview;
pub mod properties;
pub mod search;
mod server_look;
mod server_menu;
mod server_sidebar;
pub mod servers_list;
pub mod settings;
pub mod sidebar;
pub mod status;
pub mod tab_drag;
pub mod table;
pub mod tabs;
pub mod thumbs;
pub mod toast;
pub mod toolbar;
pub mod transfers;
pub mod undo_history;
#[cfg(all(unix, not(target_os = "macos")))]
pub mod xdnd;
