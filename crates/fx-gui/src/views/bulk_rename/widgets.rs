//! Small controls shared by the parts of the bulk rename dialog.

use crate::theme;
use crate::views::icons::Icon;
use eframe::egui::{Response, RichText, Ui};
use egui_theme::widgets::Button;

/// A ghost button showing only its icon.
pub(super) fn icon_button(ui: &mut Ui, glyph: Icon, tip: &str, enabled: bool) -> Response {
    ui.add_enabled(enabled, Button::icon_only(glyph, tip))
}

pub(super) fn dim(text: &str) -> RichText {
    RichText::new(text).color(theme::dim())
}
