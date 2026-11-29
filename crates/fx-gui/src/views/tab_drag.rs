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
    /// The part that takes drops: all of `rect`, or the visible tabs once the strip scrolls.
    pub view: Rect,
    pub scrolls: bool,
    pub tabs: Vec<Rect>,
}

/// How close to an end of a scrolling strip a drag makes it scroll.
const SCROLL_EDGE: f32 = 24.0;
/// Points per second.
const SCROLL_SPEED: f32 = 600.0;

impl Strip {
    /// The gap between tabs that `pos` is closest to, if `pos` lies on the visible tabs.
    fn gap_at(&self, pos: Pos2) -> Option<usize> {
        self.view
            .contains(pos)
            .then(|| self.tabs.iter().filter(|t| t.center().x < pos.x).count())
    }

    /// -1 or 1 while a drag at `pos` should scroll the strip left or right.
    fn scroll_direction(&self, pos: Pos2) -> f32 {
        if !self.scrolls {
            0.0
        } else if pos.x < self.view.left() + SCROLL_EDGE {
            -1.0
        } else if pos.x > self.view.right() - SCROLL_EDGE {
            1.0
        } else {
            0.0
        }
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

/// The window whose strip is under `pointer`, given in the coordinates of `source`,
/// and the pointer in that window's coordinates.
/// The source window is on top while it is dragged from, so nothing behind it can be hit.
fn locate(pointer: Pos2, source: &Placed, others: &[Placed]) -> Option<(WindowId, Pos2)> {
    if source.strip.rect.contains(pointer) {
        return Some((source.window, pointer));
    }
    let content = source.content?;
    let global = content.min + pointer.to_vec2();
    if content.contains(global) {
        return None;
    }
    others.iter().find_map(|other| {
        let origin = other.content.filter(|c| c.contains(global))?.min;
        let local = global - origin.to_vec2();
        other
            .strip
            .rect
            .contains(local)
            .then_some((other.window, local))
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
                view: Rect::NOTHING,
                scrolls: false,
                tabs: Vec::new(),
            }),
    }
}

/// The strip the dragged tab hovers, and the pointer on it.
fn hovered<'a>(ctx: &Context, windows: &'a [Placed]) -> Option<(&'a Placed, Pos2)> {
    let dragged = DragAndDrop::payload::<DraggedTab>(ctx)?;
    let source = windows.iter().find(|w| w.window == dragged.from)?;
    let pointer = ctx.input_for(source.viewport, |i| i.pointer.latest_pos())?;
    let (window, local) = locate(pointer, source, windows)?;
    let placed = windows.iter().find(|w| w.window == window)?;
    Some((placed, local))
}

/// Where the tab dragged out of one of `windows` would land now.
pub fn target(ctx: &Context, windows: &[Placed]) -> Option<(WindowId, usize)> {
    let (placed, pos) = hovered(ctx, windows)?;
    Some((placed.window, placed.strip.gap_at(pos)?))
}

fn scroll_id(viewport: ViewportId) -> Id {
    Id::unique(("tab-strip-scroll", viewport))
}

/// Asks the strip of this viewport to scroll `step` points to the right (negative: left) next frame.
pub fn request_scroll(ctx: &Context, step: f32) {
    let id = scroll_id(ctx.viewport_id());
    ctx.data_mut(|d| d.insert_temp(id, step));
    ctx.request_repaint();
}

/// The scrolling the strip of this viewport was asked for.
pub fn take_scroll(ctx: &Context) -> f32 {
    let id = scroll_id(ctx.viewport_id());
    ctx.data_mut(|d| d.remove_temp(id)).unwrap_or(0.0)
}

fn autoscroll(ctx: &Context, direction: f32) {
    if direction != 0.0 {
        let seconds = ctx.input(|i| i.stable_dt).min(0.1);
        request_scroll(ctx, direction * SCROLL_SPEED * seconds);
    }
}

/// Marks the gap the dragged tab would land in, when that gap is in window `here`.
pub fn highlight(ctx: &Context, windows: &[Placed], here: WindowId) {
    if !DragAndDrop::has_payload_of_type::<DraggedTab>(ctx) {
        return;
    }
    ctx.set_cursor_icon(CursorIcon::Grabbing);
    let Some((placed, pos)) = hovered(ctx, windows).filter(|(p, _)| p.window == here) else {
        return;
    };
    let strip = &placed.strip;
    autoscroll(ctx, strip.scroll_direction(pos));
    let Some(x) = strip.gap_at(pos).and_then(|gap| strip.gap_x(gap)) else {
        return;
    };
    let x = x.clamp(strip.view.left() + 1.0, strip.view.right() - 1.0);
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
                view: rect(0.0, 0.0, 200.0, 20.0),
                scrolls: false,
                tabs: vec![rect(0.0, 0.0, 50.0, 20.0), rect(50.0, 0.0, 100.0, 20.0)],
            },
        }
    }

    fn at(x: f32, y: f32) -> Option<(WindowId, usize)> {
        let source = window(1, 0.0);
        let windows = [source.clone(), window(2, 300.0)];
        let (id, pos) = locate(egui::pos2(x, y), &source, &windows)?;
        let strip = &windows.iter().find(|w| w.window == id)?.strip;
        Some((id, strip.gap_at(pos)?))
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
    fn clipped_parts_are_no_targets_and_the_ends_scroll() {
        let mut strip = window(1, 0.0).strip;
        strip.view = rect(30.0, 0.0, 170.0, 20.0);
        assert_eq!(strip.gap_at(egui::pos2(10.0, 10.0)), None);
        assert_eq!(strip.scroll_direction(egui::pos2(10.0, 10.0)), 0.0);
        strip.scrolls = true;
        assert_eq!(strip.scroll_direction(egui::pos2(10.0, 10.0)), -1.0);
        assert_eq!(strip.scroll_direction(egui::pos2(100.0, 10.0)), 0.0);
        assert_eq!(strip.scroll_direction(egui::pos2(160.0, 10.0)), 1.0);
    }

    #[test]
    fn gap_marker_sits_at_the_tab_edges() {
        let strip = window(1, 0.0).strip;
        assert_eq!(strip.gap_x(1), Some(50.0));
        assert_eq!(strip.gap_x(2), Some(100.0));
    }
}
