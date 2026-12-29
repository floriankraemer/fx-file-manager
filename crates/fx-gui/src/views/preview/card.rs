use super::centered;
use crate::theme;
use eframe::egui::{self, RichText, Ui};
use fx_app::{Explorer, format_size, t, tr};

pub(super) fn show(ui: &mut Ui, explorer: &Explorer, size: u64, message: &'static str) {
    let name = explorer
        .preview_path()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    centered(ui, |ui| {
        let strong = ui.visuals().strong_text_color();
        ui.add(egui::Label::new(RichText::new(name).color(strong)).wrap());
        ui.colored_label(theme::dim(), format_size(size));
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(t(message)).color(theme::dim())).wrap());
    });
}

pub(super) fn failed(ui: &mut Ui, message: &str) {
    let text = tr("preview.failed", &[("error", message)]);
    ui.add(egui::Label::new(RichText::new(text).color(theme::error())).wrap());
}
