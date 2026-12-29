//! The preview pane on the right: the focused file as text, Markdown, HTML, image or a short info card.

mod card;
mod footer;
mod image;
mod markdown;
mod text;

use super::CONTENT_PADDING;
use super::controls::choice;
use crate::theme;
use eframe::egui::{self, Align, Layout, RichText, Ui};
use egui_theme::widgets::{self, Button, Kind};
use fx_app::preview::{Preview, PreviewContent, PreviewMode};
use fx_app::{Explorer, t};
use std::sync::Arc;

const BUSY_SIZE: f32 = 20.0;
const SWITCH_GAP: f32 = 8.0;

/// Frame of the pane; the caller adds it to the right panel.
pub fn frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::bg())
        .inner_margin(CONTENT_PADDING)
}

/// Draws the pane. Never takes keyboard focus, so the file list keeps it.
pub fn show(ui: &mut Ui, explorer: &mut Explorer) {
    explorer.request_preview();
    if let Some(deadline) = explorer.next_preview_deadline() {
        let wait = deadline.saturating_duration_since(std::time::Instant::now());
        ui.ctx().request_repaint_after(wait);
    }
    mode_switch(ui, explorer);
    let content = explorer.preview_content().clone();
    match content {
        PreviewContent::Empty => hint(ui, t("preview.empty")),
        PreviewContent::Loading => centered(ui, |ui| {
            widgets::busy(ui, BUSY_SIZE);
        }),
        PreviewContent::NeedsConfirm => needs_confirm(ui, explorer),
        PreviewContent::Ready(preview) => ready(ui, explorer, &preview),
    }
}

fn mode_switch(ui: &mut Ui, explorer: &mut Explorer) {
    if !explorer.preview_has_modes() {
        return;
    }
    let mut mode = explorer.preview_mode();
    let options = [
        (PreviewMode::Rendered, t("preview.rendered")),
        (PreviewMode::Source, t("preview.source")),
    ];
    if choice(ui, &mut mode, &options) {
        explorer.set_preview_mode(mode);
    }
    ui.add_space(SWITCH_GAP);
}

fn centered(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.with_layout(
        Layout::top_down(Align::Center).with_main_justify(false),
        |ui| {
            ui.add_space(ui.available_height() / 3.0);
            add(ui);
        },
    );
}

fn hint(ui: &mut Ui, text: &str) {
    centered(ui, |ui| {
        ui.add(egui::Label::new(RichText::new(text).color(theme::dim())).wrap());
    });
}

fn needs_confirm(ui: &mut Ui, explorer: &mut Explorer) {
    let mut load = false;
    centered(ui, |ui| {
        ui.add(egui::Label::new(RichText::new(t("preview.network")).color(theme::dim())).wrap());
        let button = Button::new(t("preview.load")).kind(Kind::Primary);
        load = ui.add(button).clicked();
    });
    if load {
        explorer.confirm_preview();
    }
}

fn ready(ui: &mut Ui, explorer: &Explorer, preview: &Arc<Preview>) {
    match &**preview {
        Preview::Text {
            text,
            truncated,
            encoding,
            ..
        } => text::show(ui, text, *truncated, encoding.label()),
        Preview::Markdown { .. } => markdown::show(ui, preview),
        Preview::Image { .. } | Preview::Poster { .. } | Preview::Page { .. } => {
            image::show(ui, preview)
        }
        Preview::Binary { size } => card::show(ui, explorer, *size, "preview.binary"),
        Preview::TooLarge { size } => card::show(ui, explorer, *size, "preview.too_large"),
        Preview::Unsupported { size } => card::show(ui, explorer, *size, "preview.unsupported"),
        Preview::Failed(message) => card::failed(ui, message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::wait_for;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// The pane for the only file of a fresh folder, once its preview is there.
    fn pane(dir: &tempfile::TempDir, name: &str) -> Harness<'static, Explorer> {
        std::fs::write(dir.path().join(name), "# title").unwrap();
        let mut explorer = Explorer::new(dir.path().to_path_buf(), || {});
        wait_for(&mut explorer, |e| e.entry_path(0).is_some());
        explorer.active_mut().select(Some(0));
        let mut harness = Harness::new_ui_state(show, explorer);
        settle(&mut harness);
        harness
    }

    /// Draws until the preview is loaded; the busy indicator never lets the harness rest before that.
    fn settle(harness: &mut Harness<'static, Explorer>) {
        harness.step();
        wait_for(harness.state_mut(), |e| {
            matches!(e.preview_content(), PreviewContent::Ready(_))
        });
        harness.run();
    }

    #[test]
    fn clicking_source_shows_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let mut harness = pane(&dir, "a.md");
        harness.get_by_label(t("preview.source")).click();
        harness.step();
        assert_eq!(harness.state().preview_mode(), PreviewMode::Source);
        settle(&mut harness);
        let PreviewContent::Ready(preview) = harness.state().preview_content() else {
            panic!("not loaded");
        };
        assert!(matches!(**preview, Preview::Text { .. }));
        harness.get_by_label(t("preview.rendered"));
    }

    #[test]
    fn a_plain_text_file_has_no_switch() {
        let dir = tempfile::tempdir().unwrap();
        let harness = pane(&dir, "a.txt");
        assert!(harness.query_by_label(t("preview.source")).is_none());
    }
}
