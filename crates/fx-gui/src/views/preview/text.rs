use crate::theme;
use eframe::egui::{self, RichText, ScrollArea, TextWrapMode, Ui};
use fx_app::tr;

pub(super) fn show(ui: &mut Ui, text: &str, truncated: bool, encoding: &str) {
    let footer = if truncated {
        tr("preview.footer_truncated", &[("encoding", encoding)])
    } else {
        tr("preview.footer", &[("encoding", encoding)])
    };
    egui::Panel::bottom("preview_footer")
        .frame(egui::Frame::new())
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.colored_label(theme::dim(), footer);
        });
    ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        let body = RichText::new(text).monospace().color(theme::text());
        ui.add(
            egui::Label::new(body)
                .wrap_mode(TextWrapMode::Extend)
                .selectable(true),
        );
    });
}
