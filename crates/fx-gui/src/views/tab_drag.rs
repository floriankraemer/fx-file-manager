//! Dragging a tab to a new position in its tab strip, or into the strip of another window.

use super::dnd;
use crate::theme;
use eframe::egui::{
    self, Context, CursorIcon, DragAndDrop, Id, LayerId, Order, Pos2, Rect, Stroke, ViewportId,
};
use fx_app::WindowId;

/// The drag payload: a tab and the window it was picked up in.
#[derive(Clone, Copy)]
pub struct DraggedTab {
    pub tab: u64,
    pub from: WindowId,
}

/// Where the tab strip and its tabs sit in a window, in that window's coordinates.
#[derive(Clone, Debug)]
pub struct Strip {
    pub rect: Rect,
    pub tabs: Vec<Rect>,
}

impl Strip {
    /// The gap between tabs that `pos` is closest to, if `pos` lies on the strip.
    fn gap_at(&self, pos: Pos2) -> Option<usize> {
        self.rect
            .contains(pos)
            .then(|| self.tabs.iter().filter(|t| t.center().x < pos.x).count())
    }

    /// The horizontal position of gap `gap`.
    fn gap_x(&self, gap: usize) -> Option<f32> {
        match self.tabs.get(gap) {
            Some(tab) => Some(tab.left()),
            None => self.tabs.last().map(Rect::right),
        }
    }
}

/// A window as seen by a tab drag.
#[derive(Clone, Debug)]
pub struct Placed {
    pub viewport: ViewportId,
    pub window: WindowId,
    /// Global content rectangle; unknown on platforms that hide window positions.
    pub content: Option<Rect>,
    pub strip: Strip,
}

/// The window and gap under `pointer`, given in the coordinates of `source`.
/// The source window is on top while it is dragged from, so nothing behind it can be hit.
pub fn locate(pointer: Pos2, source: &Placed, others: &[Placed]) -> Option<(WindowId, usize)> {
    if let Some(gap) = source.strip.gap_at(pointer) {
        return Some((source.window, gap));
    }
    let content = source.content?;
    let global = content.min + pointer.to_vec2();
    if content.contains(global) {
        return None;
    }
    others.iter().find_map(|other| {
        let origin = other.content.filter(|c| c.contains(global))?.min;
        let gap = other.strip.gap_at(global - origin.to_vec2())?;
        Some((other.window, gap))
    })
}

fn strip_id(viewport: ViewportId) -> Id {
    Id::unique(("tab-strip", viewport))
}

/// Remembers the strip drawn in this viewport, so drags from any window can find it.
pub fn record_strip(ctx: &Context, strip: Strip) {
    let id = strip_id(ctx.viewport_id());
    ctx.data_mut(|d| d.insert_temp(id, strip));
}

/// Window `window`, shown in `viewport`, with the strip it drew last.
pub fn placed(ctx: &Context, viewport: ViewportId, window: WindowId) -> Placed {
    Placed {
        viewport,
        window,
        content: dnd::content_rect(ctx, viewport),
        strip: ctx
            .data(|d| d.get_temp(strip_id(viewport)))
            .unwrap_or_else(|| Strip {
                rect: Rect::NOTHING,
                tabs: Vec::new(),
            }),
    }
}

/// Where the tab dragged out of one of `windows` would land now.
pub fn target(ctx: &Context, windows: &[Placed]) -> Option<(WindowId, usize)> {
    let dragged = DragAndDrop::payload::<DraggedTab>(ctx)?;
    let source = windows.iter().find(|w| w.window == dragged.from)?;
    let pointer = ctx.input_for(source.viewport, |i| i.pointer.latest_pos())?;
    locate(pointer, source, windows)
}

/// Marks the gap the dragged tab would land in, when that gap is in window `here`.
pub fn highlight(ctx: &Context, windows: &[Placed], here: WindowId) {
    if !DragAndDrop::has_payload_of_type::<DraggedTab>(ctx) {
        return;
    }
    ctx.set_cursor_icon(CursorIcon::Grabbing);
    let Some((window, gap)) = target(ctx, windows) else {
        return;
    };
    if window != here {
        return;
    }
    let Some(strip) = windows.iter().find(|w| w.window == here).map(|w| &w.strip) else {
        return;
    };
    let Some(x) = strip.gap_x(gap) else {
        return;
    };
    let layer = LayerId::new(Order::Foreground, Id::unique("tab-drop-marker"));
    ctx.layer_painter(layer).line_segment(
        [
            egui::pos2(x, strip.rect.top()),
            egui::pos2(x, strip.rect.bottom()),
        ],
        Stroke::new(2.0, theme::accent()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1))
    }

    /// A 200x100 window at `x` whose strip holds two 50 wide tabs.
    fn window(id: WindowId, x: f32) -> Placed {
        Placed {
            viewport: ViewportId::from_hash_of(id),
            window: id,
            content: Some(rect(x, 0.0, x + 200.0, 100.0)),
            strip: Strip {
                rect: rect(0.0, 0.0, 200.0, 20.0),
                tabs: vec![rect(0.0, 0.0, 50.0, 20.0), rect(50.0, 0.0, 100.0, 20.0)],
            },
        }
    }

    fn at(x: f32, y: f32) -> Option<(WindowId, usize)> {
        let source = window(1, 0.0);
        locate(
            egui::pos2(x, y),
            &source,
            &[source.clone(), window(2, 300.0)],
        )
    }

    #[test]
    fn own_strip_gives_the_nearest_gap() {
        assert_eq!(at(10.0, 10.0), Some((1, 0)));
        assert_eq!(at(60.0, 10.0), Some((1, 1)));
        assert_eq!(at(180.0, 10.0), Some((1, 2)));
    }

    #[test]
    fn another_window_s_strip_is_found_through_global_coordinates() {
        assert_eq!(at(380.0, 10.0), Some((2, 2)));
    }

    #[test]
    fn outside_every_strip_there_is_no_target() {
        assert_eq!(at(10.0, 60.0), None);
        assert_eq!(at(380.0, 60.0), None);
        assert_eq!(at(250.0, 10.0), None);
    }

    #[test]
    fn source_window_hides_what_lies_behind_it() {
        let source = window(1, 0.0);
        let hit = locate(egui::pos2(100.0, 60.0), &source, &[window(2, 0.0)]);
        assert_eq!(hit, None);
    }

    #[test]
    fn gap_marker_sits_at_the_tab_edges() {
        let strip = window(1, 0.0).strip;
        assert_eq!(strip.gap_x(1), Some(50.0));
        assert_eq!(strip.gap_x(2), Some(100.0));
    }
}
