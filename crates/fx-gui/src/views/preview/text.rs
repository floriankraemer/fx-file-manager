use super::footer;
use crate::theme;
use eframe::egui::{self, RichText, ScrollArea, TextWrapMode, Ui};

pub(super) fn show(ui: &mut Ui, text: &str, truncated: bool, encoding: &str) {
    footer::show(ui, truncated, encoding);
    ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        let body = RichText::new(text).monospace().color(theme::text());
        ui.add(
            egui::Label::new(body)
                .wrap_mode(TextWrapMode::Extend)
                .selectable(true),
        );
    });
}
