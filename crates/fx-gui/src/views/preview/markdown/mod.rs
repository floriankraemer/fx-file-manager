//! A rendered Markdown document, wrapped to the pane.

mod blocks;
mod culling;
mod inline;

use super::footer;
use culling::Culling;
use eframe::egui::{Id, ScrollArea, TextStyle, Ui};
use fx_app::preview::Preview;
use std::sync::Arc;

/// Draws a Markdown preview; other previews have no document.
pub(super) fn show(ui: &mut Ui, preview: &Arc<Preview>) {
    let Preview::Markdown {
        document,
        truncated,
        encoding,
        ..
    } = &**preview
    else {
        return;
    };
    footer::show(ui, *truncated, encoding.label());
    let scroll = ScrollArea::vertical()
        .id_salt(Arc::as_ptr(preview).addr())
        .auto_shrink(false);
    scroll.show(ui, |ui| {
        let line = ui.text_style_height(&TextStyle::Body);
        let spacing = ui.spacing_mut();
        spacing.item_spacing.y = blocks::BLOCK_GAP;
        // Rows and check boxes are as high as a line of text, not as a button.
        spacing.interact_size.y = line;
        spacing.icon_width = line;
        let id = Id::unique("fx-preview-markdown");
        let mut culling: Culling = ui.data_mut(|d| d.remove_temp(id)).unwrap_or_default();
        culling.retarget(preview, ui.available_width());
        blocks::show(&mut culling, ui, &document.blocks);
        ui.data_mut(|d| d.insert_temp(id, culling));
    });
}
