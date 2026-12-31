//! One module per screen region. Each renders `fx-app` state and calls its methods.

pub use egui_theme::widgets::CONTENT_PADDING;

use egui_theme::widgets::Button;

pub mod about;
pub mod banner;
pub mod bulk_rename;
pub mod commandbar;
pub mod compress;
pub mod connect;
mod controls;
mod custom_menu;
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
#[cfg(target_os = "macos")]
pub mod native_drag;
#[cfg(windows)]
pub mod network_folder;
pub mod palette;
mod path_bar;
mod path_dropdown;
pub mod preview;
pub mod properties;
mod row;
pub mod search;
mod server_look;
mod server_menu;
mod server_sidebar;
pub mod servers_list;
pub mod settings;
#[cfg(windows)]
pub mod shell_drag;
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

/// Shows `hint` in the button's tooltip, unless the command has no shortcut.
fn with_shortcut<'a>(button: Button<'a>, hint: &'a str) -> Button<'a> {
    if hint.is_empty() {
        return button;
    }
    button.shortcut(hint)
}
