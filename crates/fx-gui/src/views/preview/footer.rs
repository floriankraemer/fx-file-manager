use crate::theme;
use eframe::egui::{self, Ui};
use fx_app::tr;

/// The line below a text preview: its encoding and whether the file goes on.
pub(super) fn show(ui: &mut Ui, truncated: bool, encoding: &str) {
    let key = if truncated {
        "preview.footer_truncated"
    } else {
        "preview.footer"
    };
    let footer = tr(key, &[("encoding", encoding)]);
    egui::Panel::bottom("preview_footer")
        .frame(egui::Frame::new())
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.colored_label(theme::dim(), footer);
        });
}
