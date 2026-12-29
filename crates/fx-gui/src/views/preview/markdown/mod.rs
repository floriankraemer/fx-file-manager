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

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use fx_app::preview::TextEncoding;
    use fx_app::preview::markdown::{Alignment, Block, Document, Inline, ListItem, Span};

    fn inlines(text: &str) -> Vec<Inline> {
        let styled = Span {
            text: text.into(),
            bold: true,
            italic: true,
            strike: true,
            code: true,
            link: None,
        };
        vec![Inline::Text(styled), Inline::Break]
    }

    fn every_block() -> Vec<Block> {
        let link = Span {
            text: "a link".into(),
            link: Some("https://example.test".into()),
            ..Span::default()
        };
        let item = |task| ListItem {
            task,
            blocks: vec![Block::Paragraph(inlines("item"))],
        };
        vec![
            Block::Heading {
                level: 6,
                inlines: inlines("heading"),
            },
            Block::Paragraph(vec![Inline::Text(link)]),
            Block::List {
                start: Some(u64::MAX),
                items: vec![item(None), item(Some(true))],
            },
            Block::List {
                start: None,
                items: vec![item(None)],
            },
            Block::Quote(vec![Block::Rule]),
            Block::Code {
                text: "code\n".into(),
            },
            Block::Table {
                header: vec![inlines("left"), inlines("centre"), inlines("right")],
                rows: vec![vec![inlines("1"), inlines("2"), inlines("3")]],
                alignments: vec![Alignment::Left, Alignment::Center, Alignment::Right],
            },
        ]
    }

    #[test]
    fn every_kind_of_block_is_drawn() {
        let preview = Arc::new(Preview::Markdown {
            document: Document {
                blocks: every_block(),
            },
            truncated: true,
            encoding: TextEncoding::Utf8,
            size: 1,
        });
        let mut harness = Harness::builder()
            .with_size([600.0, 800.0])
            .build_ui(move |ui| show(ui, &preview));
        // The second frame uses the sizes measured by the first.
        harness.run();
        harness.get_by_label("a link");
    }
}
