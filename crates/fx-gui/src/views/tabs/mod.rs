//! The tab strip with its tab groups. Tabs shrink to fit, and scroll once they are at their narrowest.

mod chip;
pub(in crate::views) mod editor;
mod intent;
mod layout;
mod list;
mod overflow;
mod strip;
mod tab;
mod tab_menu;
#[cfg(test)]
mod tests;

use crate::action::Action;
use eframe::egui::{Frame, Margin, Style, Ui};
use egui_theme::widgets::{CONTENT_PADDING, bar_frame};
use fx_app::Explorer;

pub use editor::open as edit_group;
pub use intent::new_group;

/// The frame of the panel the strip sits in: no bottom margin, so the strip rests on the border.
pub fn frame(style: &Style) -> Frame {
    bar_frame(style.visuals.panel_fill).inner_margin(Margin {
        left: CONTENT_PADDING,
        right: CONTENT_PADDING,
        top: 4,
        bottom: 0,
    })
}

pub fn show(ui: &mut Ui, explorer: &mut Explorer, actions: &mut Vec<Action>) {
    let mut intents = Vec::new();
    let slots = strip::show(ui, explorer, &mut intents);
    for intent in intents {
        intent::apply(ui.ctx(), explorer, intent, actions);
    }
    editor::show(ui, explorer, &slots, actions);
}
