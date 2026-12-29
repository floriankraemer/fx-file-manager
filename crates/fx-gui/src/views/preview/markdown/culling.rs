//! egui lays out everything it is given, so what is scrolled out of sight only reserves the room it
//! took when it was last drawn.

use eframe::egui::{Rect, Ui, Vec2};
use fx_app::preview::Preview;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Default)]
pub(super) struct Culling {
    /// Held so that the addresses the sizes are keyed by cannot be reused.
    preview: Option<Arc<Preview>>,
    width: f32,
    sizes: HashMap<usize, Vec2>,
}

impl Culling {
    /// Forgets the sizes when they were measured for another document or wrap width.
    pub fn retarget(&mut self, preview: &Arc<Preview>, width: f32) {
        let same = self
            .preview
            .as_ref()
            .is_some_and(|p| Arc::ptr_eq(p, preview));
        if same && self.width == width {
            return;
        }
        self.preview = Some(Arc::clone(preview));
        self.width = width;
        self.sizes.clear();
    }

    /// The width `item` had when it was last drawn.
    pub fn width_of<T>(&self, item: &T) -> f32 {
        self.sizes.get(&address(item)).map_or(0.0, |size| size.x)
    }

    /// Draws `item` with `add` if it is in view or was never measured.
    pub fn draw<T>(&mut self, ui: &mut Ui, item: &T, add: impl FnOnce(&mut Self, &mut Ui)) {
        let key = address(item);
        if let Some(&size) = self.sizes.get(&key)
            && !ui.is_rect_visible(Rect::from_min_size(ui.cursor().min, size))
        {
            ui.allocate_space(size);
            return;
        }
        let size = ui.scope(|ui| add(self, ui)).response.rect.size();
        self.sizes.insert(key, size);
    }
}

pub(super) fn address<T>(item: &T) -> usize {
    std::ptr::from_ref(item).addr()
}
