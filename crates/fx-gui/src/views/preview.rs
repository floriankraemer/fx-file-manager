//! The preview pane on the right: the focused file as text, image or a short info card.

use super::CONTENT_PADDING;
use crate::theme;
use eframe::egui::{
    self, Align, ColorImage, Context, Layout, RichText, ScrollArea, TextWrapMode, TextureHandle,
    TextureOptions, Ui, vec2,
};
use egui_theme::widgets::{self, Button, Kind};
use fx_app::preview::{Preview, PreviewContent};
use fx_app::{Explorer, format_size, t, tr};
use std::sync::Arc;

const BUSY_SIZE: f32 = 20.0;
/// Room kept below an image for its caption.
const CAPTION_HEIGHT: f32 = 32.0;

/// The one texture of the pane, tied to the preview it was uploaded from.
struct Shown {
    preview: usize,
    texture: TextureHandle,
}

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
        } => text_view(ui, text, *truncated, encoding.label()),
        Preview::Image {
            width,
            height,
            source_width,
            source_height,
            rgba,
            size,
        } => {
            let texture = texture_for(ui.ctx(), preview, [*width, *height], rgba);
            let caption = tr(
                "preview.image_caption",
                &[
                    ("width", &source_width.to_string()),
                    ("height", &source_height.to_string()),
                    ("size", &format_size(*size)),
                ],
            );
            image_view(ui, &texture, [*source_width, *source_height], &caption);
        }
        Preview::Poster {
            width,
            height,
            rgba,
            size,
        } => {
            let texture = texture_for(ui.ctx(), preview, [*width, *height], rgba);
            image_view(ui, &texture, [*width, *height], &format_size(*size));
        }
        Preview::Binary { size } => card(ui, explorer, *size, "preview.binary"),
        Preview::TooLarge { size } => card(ui, explorer, *size, "preview.too_large"),
        Preview::Unsupported { size } => card(ui, explorer, *size, "preview.unsupported"),
        Preview::Failed(message) => {
            let text = tr("preview.failed", &[("error", message)]);
            ui.add(egui::Label::new(RichText::new(text).color(theme::error())).wrap());
        }
    }
}

fn text_view(ui: &mut Ui, text: &str, truncated: bool, encoding: &str) {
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

fn image_view(ui: &mut Ui, texture: &TextureHandle, source: [u32; 2], caption: &str) {
    let source = vec2(source[0] as f32, source[1] as f32);
    let room = vec2(
        ui.available_width(),
        (ui.available_height() - CAPTION_HEIGHT).max(1.0),
    );
    let size = source * (room.x / source.x).min(room.y / source.y).min(1.0);
    ui.vertical_centered(|ui| {
        ui.add_space(((room.y - size.y) / 2.0).max(0.0));
        ui.add(egui::Image::new((texture.id(), size)));
        ui.add_space(4.0);
        ui.colored_label(theme::dim(), caption);
    });
}

fn card(ui: &mut Ui, explorer: &Explorer, size: u64, message: &'static str) {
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

/// Uploads the image once per preview; later frames reuse the texture.
fn texture_for(
    ctx: &Context,
    preview: &Arc<Preview>,
    size: [u32; 2],
    rgba: &[u8],
) -> TextureHandle {
    let id = egui::Id::unique("fx-preview-texture");
    let key = Arc::as_ptr(preview) as usize;
    let cached = ctx.data(|d| d.get_temp::<Arc<Shown>>(id));
    if let Some(shown) = cached.filter(|s| s.preview == key) {
        return shown.texture.clone();
    }
    let image = ColorImage::from_rgba_unmultiplied([size[0] as usize, size[1] as usize], rgba);
    let texture = ctx.load_texture("fx-preview", image, TextureOptions::LINEAR);
    let shown = Arc::new(Shown {
        preview: key,
        texture: texture.clone(),
    });
    ctx.data_mut(|d| d.insert_temp(id, shown));
    texture
}
