use super::footer;
use crate::theme;
use eframe::egui::{
    self, ColorImage, Context, ScrollArea, TextureHandle, TextureOptions, Ui, vec2,
};
use fx_app::preview::Preview;
use fx_app::{format_size, tr};
use std::sync::Arc;

/// Room kept below an image for its caption.
const CAPTION_HEIGHT: f32 = 32.0;

/// The one texture of the pane, tied to the preview it was uploaded from.
struct Shown {
    preview: usize,
    texture: TextureHandle,
}

/// Draws a decoded image, a rendered page or an OS-rendered still; other previews have no picture.
pub(super) fn show(ui: &mut Ui, preview: &Arc<Preview>) {
    match &**preview {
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
        Preview::Page {
            width,
            height,
            rgba,
            size,
        } => {
            let texture = texture_for(ui.ctx(), preview, [*width, *height], rgba);
            footer::line(ui, &format_size(*size));
            page_view(ui, preview, &texture, [*width, *height]);
        }
        _ => {}
    }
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

/// A page fills the width of the pane and scrolls; each preview starts at its top.
fn page_view(ui: &mut Ui, preview: &Arc<Preview>, texture: &TextureHandle, source: [u32; 2]) {
    let source = vec2(source[0] as f32, source[1] as f32);
    let scroll = ScrollArea::vertical()
        .id_salt(Arc::as_ptr(preview).addr())
        .auto_shrink(false);
    scroll.show(ui, |ui| {
        let size = source * (ui.available_width() / source.x).min(1.0);
        ui.vertical_centered(|ui| ui.add(egui::Image::new((texture.id(), size))));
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
