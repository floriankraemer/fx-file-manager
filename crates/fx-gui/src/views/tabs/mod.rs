//! The tab strip with its tab groups. Tabs shrink to fit, and scroll once they are at their narrowest.

mod chip;
mod intent;
mod layout;
mod overflow;
mod strip;
mod tab;
#[cfg(test)]
mod tests;

use eframe::egui::{Frame, Margin, Style, Ui};
use fx_app::Explorer;

/// The frame of the panel the strip sits in: no bottom margin, so the strip rests on the border.
pub fn frame(style: &Style) -> Frame {
    Frame::side_top_panel(style).inner_margin(Margin {
        left: 8,
        right: 8,
        top: 6,
        bottom: 0,
    })
}

pub fn show(ui: &mut Ui, explorer: &mut Explorer) {
    let mut intents = Vec::new();
    strip::show(ui, explorer, &mut intents);
    for intent in intents {
        intent::apply(explorer, intent);
    }
}
