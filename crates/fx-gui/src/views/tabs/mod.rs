//! The tab strip with its tab groups. Tabs shrink to fit, and scroll once they are at their narrowest.

mod chip;
pub(in crate::views) mod editor;
mod intent;
mod layout;
mod list;
mod overflow;
mod strip;
mod tab_menu;
#[cfg(test)]
mod tests;

use crate::action::Action;
use eframe::egui::Ui;
use fx_app::Explorer;

pub use editor::open as edit_group;
pub use egui_theme::widgets::tab_strip_frame as frame;
pub use intent::new_group;

pub fn show(ui: &mut Ui, explorer: &mut Explorer, actions: &mut Vec<Action>) {
    let mut intents = Vec::new();
    let slots = strip::show(ui, explorer, &mut intents);
    for intent in intents {
        intent::apply(ui.ctx(), explorer, intent, actions);
    }
    editor::show(ui, explorer, &slots, actions);
}
