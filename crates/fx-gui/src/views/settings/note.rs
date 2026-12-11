//! The dim help text under a settings control.

use crate::theme;
use eframe::egui::{self, RichText, Ui};

/// A dim help text under a control, `indent` px in.
pub(super) fn note(ui: &mut Ui, text: &str, indent: f32) {
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: indent as i8,
            ..egui::Margin::ZERO
        })
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).small().color(theme::dim())).wrap());
        });
}
