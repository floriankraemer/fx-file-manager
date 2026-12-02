//! Dragging a tab or a tab group to a new place in its strip, or into the strip of another window.

use super::dnd;
use crate::theme;
use eframe::egui::{
    self, Context, CursorIcon, DragAndDrop, Id, LayerId, Order, Pos2, Rect, Stroke, StrokeKind,
    ViewportId,
};
use fx_app::WindowId;

/// What is being dragged, by id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dragged {
    Tab(u64),
    Group(u64),
}

/// The drag payload: the dragged item and the window it was picked up in.
#[derive(Clone, Copy)]
pub struct DraggedItem {
    pub item: Dragged,
    pub from: WindowId,
}

/// A group and where its tabs sit in the tab list, hidden ones included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub id: u64,
    pub first: usize,
    pub len: usize,
}

/// A tab or a group chip as drawn.
#[derive(Clone, Debug)]
pub struct Slot {
    pub rect: Rect,
    /// Index and id of a tab; `None` for a chip.
    pub tab: Option<(usize, u64)>,
    /// The group the chip heads or the tab belongs to.
    pub group: Option<Span>,
}

impl Slot {
    /// The gap in the tab list in front of this slot.
    fn gap(&self) -> usize {
        let chip_gap = || self.group.map_or(0, |g| g.first);
        self.tab.map_or_else(chip_gap, |(index, _)| index)
    }
}

/// Where a dragged item ends up when it is dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    /// In the gap before position `gap`, as a member of `group`.
    Gap { gap: usize, group: Option<u64> },
    /// Onto the ungrouped tab with this id, which puts both into a new group.
    Onto(u64),
}

/// How a landing is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    Line(f32),
    Tab(Rect),
}

#[derive(Clone, Copy, Debug)]
struct Target {
    landing: Landing,
    mark: Mark,
}

/// Where the tab strip and its slots sit in a window, in that window's coordinates.
#[derive(Clone, Debug)]
pub struct Strip {
    pub rect: Rect,
    /// The part that takes drops: all of `rect`, or the visible tabs once the strip scrolls.
    pub view: Rect,
    pub scrolls: bool,
    pub slots: Vec<Slot>,
    /// Number of tabs, hidden ones included.
    pub tabs: usize,
}

/// How close to an end of a scrolling strip a drag makes it scroll.
const SCROLL_EDGE: f32 = 24.0;
/// Points per second.
const SCROLL_SPEED: f32 = 600.0;
/// Distance of the drop line from the slot it is next to: the middle of the space between slots.
const LINE_OFFSET: f32 = 3.0;

fn line_before(rect: Rect, gap: usize, group: Option<u64>) -> Target {
    Target {
        landing: Landing::Gap { gap, group },
        mark: Mark::Line(rect.left() - LINE_OFFSET),
    }
}

fn line_after(rect: Rect, gap: usize, group: Option<u64>) -> Target {
    Target {
        landing: Landing::Gap { gap, group },
        mark: Mark::Line(rect.right() + LINE_OFFSET),
    }
}

impl Strip {
    /// Where `item` dropped at `pos` lands, if `pos` lies on the visible strip.
    fn target_at(&self, pos: Pos2, item: Dragged) -> Option<Target> {
        if !self.view.contains(pos) {
            return None;
        }
        let Some(slot) = self.slots.iter().find(|s| pos.x < s.rect.right()) else {
            let end = self.slots.last().map_or(self.rect, |s| s.rect);
            return Some(line_after(end, self.tabs, None));
        };
        Some(match item {
            Dragged::Tab(tab) => tab_target(slot, pos.x, tab),
            Dragged::Group(_) => self.group_target(slot, pos.x),
        })
    }

    /// A group never lands inside a group: it goes in front of or behind the one pointed at.
    fn group_target(&self, slot: &Slot, x: f32) -> Target {
        let Some(span) = slot.group else {
            return beside(slot, x);
        };
        let members = self.slots.iter().filter(|s| s.group == Some(span));
        let extent = members.fold(slot.rect, |all, s| all.union(s.rect));
        if x < extent.center().x {
            line_before(extent, span.first, None)
        } else {
            line_after(extent, span.first + span.len, None)
        }
    }
}

/// In front of or behind the slot, outside of any group.
fn beside(slot: &Slot, x: f32) -> Target {
    if x < slot.rect.center().x {
        line_before(slot.rect, slot.gap(), None)
    } else {
        line_after(slot.rect, slot.gap() + 1, None)
    }
}

/// Where a tab lands when `x` is on `slot` or in the space in front of it.
fn tab_target(slot: &Slot, x: f32, dragged: u64) -> Target {
    let group = slot.group.map(|g| g.id);
    // Every member follows its chip or another member, so the space in front of one is inside the group.
    let inside = group.filter(|_| slot.tab.is_some());
    if x < slot.rect.left() {
        return line_before(slot.rect, slot.gap(), inside);
    }
    let first_half = x < slot.rect.center().x;
    let Some((index, id)) = slot.tab else {
        // A chip: its left half is in front of the group, its right half the group's start.
        return if first_half {
            line_before(slot.rect, slot.gap(), None)
        } else {
            line_after(slot.rect, slot.gap(), group)
        };
    };
    let middle = (x - slot.rect.center().x).abs() < slot.rect.width() / 4.0;
    if group.is_none() && id != dragged && middle {
        return Target {
            landing: Landing::Onto(id),
            mark: Mark::Tab(slot.rect),
        };
    }
    if first_half {
        line_before(slot.rect, index, group)
    } else {
        line_after(slot.rect, index + 1, group)
    }
}

impl Strip {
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

/// Global pointer position of a drag that is over none of `windows`, so it can open a window there.
/// Unknown where the platform hides window positions.
pub fn outside_windows(ctx: &Context, windows: &[Placed]) -> Option<Pos2> {
    let dragged = DragAndDrop::payload::<DraggedItem>(ctx)?;
    let source = windows.iter().find(|w| w.window == dragged.from)?;
    let pointer = ctx.input_for(source.viewport, |i| i.pointer.latest_pos())?;
    let global = source.content?.min + pointer.to_vec2();
    free_of_windows(global, windows).then_some(global)
}

/// True when every window knows where it is and `global` is on none of them.
fn free_of_windows(global: Pos2, windows: &[Placed]) -> bool {
    let covers = |w: &Placed| w.content.map(|c| c.contains(global));
    windows.iter().all(|w| covers(w) == Some(false))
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
                slots: Vec::new(),
                tabs: 0,
            }),
    }
}

/// The strip the dragged item hovers, the pointer on it, and the item.
fn hovered<'a>(ctx: &Context, windows: &'a [Placed]) -> Option<(&'a Placed, Pos2, Dragged)> {
    let dragged = DragAndDrop::payload::<DraggedItem>(ctx)?;
    let source = windows.iter().find(|w| w.window == dragged.from)?;
    let pointer = ctx.input_for(source.viewport, |i| i.pointer.latest_pos())?;
    let (window, local) = locate(pointer, source, windows)?;
    let placed = windows.iter().find(|w| w.window == window)?;
    Some((placed, local, dragged.item))
}

/// Where the item dragged out of one of `windows` would land now.
pub fn target(ctx: &Context, windows: &[Placed]) -> Option<(WindowId, Landing)> {
    let (placed, pos, item) = hovered(ctx, windows)?;
    let target = placed.strip.target_at(pos, item)?;
    Some((placed.window, target.landing))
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

/// Shows where the dragged item would land, when that is in window `here`.
pub fn highlight(ctx: &Context, windows: &[Placed], here: WindowId) {
    if !DragAndDrop::has_payload_of_type::<DraggedItem>(ctx) {
        return;
    }
    ctx.set_cursor_icon(CursorIcon::Grabbing);
    let Some((placed, pos, item)) = hovered(ctx, windows).filter(|(p, ..)| p.window == here) else {
        return;
    };
    let strip = &placed.strip;
    autoscroll(ctx, strip.scroll_direction(pos));
    if let Some(target) = strip.target_at(pos, item) {
        paint(ctx, strip, target.mark);
    }
}

fn paint(ctx: &Context, strip: &Strip, mark: Mark) {
    let layer = LayerId::new(Order::Foreground, Id::unique("tab-drop-marker"));
    let painter = ctx.layer_painter(layer);
    let accent = theme::accent();
    match mark {
        Mark::Line(x) => {
            let x = x.clamp(strip.view.left() + 1.0, strip.view.right() - 1.0);
            let ends = [
                egui::pos2(x, strip.rect.top()),
                egui::pos2(x, strip.rect.bottom()),
            ];
            painter.line_segment(ends, Stroke::new(2.0, accent));
        }
        Mark::Tab(rect) => {
            painter.rect(
                rect.expand(1.0),
                4.0,
                accent.gamma_multiply(0.2),
                Stroke::new(2.0, accent),
                StrokeKind::Outside,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROUP: Span = Span {
        id: 7,
        first: 1,
        len: 2,
    };

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1))
    }

    fn slot(x0: f32, x1: f32, tab: Option<(usize, u64)>, group: Option<Span>) -> Slot {
        Slot {
            rect: rect(x0, 0.0, x1, 20.0),
            tab,
            group,
        }
    }

    /// Tab 10 at 0..80, the chip of group 7 at 90..110, its tabs 11 and 12 at 120..200 and 210..290,
    /// tab 13 at 300..380.
    fn strip() -> Strip {
        Strip {
            rect: rect(0.0, 0.0, 500.0, 20.0),
            view: rect(0.0, 0.0, 500.0, 20.0),
            scrolls: false,
            slots: vec![
                slot(0.0, 80.0, Some((0, 10)), None),
                slot(90.0, 110.0, None, Some(GROUP)),
                slot(120.0, 200.0, Some((1, 11)), Some(GROUP)),
                slot(210.0, 290.0, Some((2, 12)), Some(GROUP)),
                slot(300.0, 380.0, Some((3, 13)), None),
            ],
            tabs: 4,
        }
    }

    fn land(x: f32, item: Dragged) -> Option<Landing> {
        let target = strip().target_at(egui::pos2(x, 10.0), item);
        target.map(|t| t.landing)
    }

    fn gap(gap: usize, group: Option<u64>) -> Option<Landing> {
        Some(Landing::Gap { gap, group })
    }

    #[test]
    fn ungrouped_tabs_take_reorders_at_the_edges_and_grouping_in_the_middle() {
        let dragged = Dragged::Tab(13);
        assert_eq!(land(10.0, dragged), gap(0, None));
        assert_eq!(land(40.0, dragged), Some(Landing::Onto(10)));
        assert_eq!(land(70.0, dragged), gap(1, None));
        // Never onto itself.
        assert_eq!(land(330.0, dragged), gap(3, None));
    }

    #[test]
    fn pointing_at_a_member_joins_and_pointing_outside_does_not() {
        let dragged = Dragged::Tab(10);
        assert_eq!(land(95.0, dragged), gap(1, None), "chip, left half");
        assert_eq!(land(105.0, dragged), gap(1, Some(7)), "chip, right half");
        assert_eq!(land(115.0, dragged), gap(1, Some(7)), "after the chip");
        assert_eq!(land(130.0, dragged), gap(1, Some(7)));
        assert_eq!(land(160.0, dragged), gap(2, Some(7)), "no new group");
        assert_eq!(land(205.0, dragged), gap(2, Some(7)), "between members");
        assert_eq!(land(280.0, dragged), gap(3, Some(7)), "last member");
        assert_eq!(land(295.0, dragged), gap(3, None), "behind the group");
        assert_eq!(land(310.0, dragged), gap(3, None));
        assert_eq!(land(450.0, dragged), gap(4, None));
    }

    #[test]
    fn a_group_never_lands_inside_a_group() {
        let dragged = Dragged::Group(9);
        assert_eq!(land(30.0, dragged), gap(0, None));
        assert_eq!(land(60.0, dragged), gap(1, None));
        for x in [95.0, 140.0, 185.0] {
            assert_eq!(land(x, dragged), gap(1, None), "{x}");
        }
        for x in [195.0, 280.0] {
            assert_eq!(land(x, dragged), gap(3, None), "{x}");
        }
        assert_eq!(land(450.0, dragged), gap(4, None));
    }

    #[test]
    fn the_drop_line_sits_between_the_slots() {
        let mark = |x| {
            let target = strip().target_at(egui::pos2(x, 10.0), Dragged::Tab(10));
            target.map(|t| t.mark)
        };
        assert_eq!(mark(130.0), Some(Mark::Line(117.0)));
        assert_eq!(mark(280.0), Some(Mark::Line(293.0)));
        assert_eq!(mark(450.0), Some(Mark::Line(383.0)));
    }

    #[test]
    fn clipped_parts_are_no_targets_and_the_ends_scroll() {
        let mut strip = strip();
        strip.view = rect(30.0, 0.0, 470.0, 20.0);
        let at = |x| egui::pos2(x, 10.0);
        assert!(strip.target_at(at(10.0), Dragged::Tab(13)).is_none());
        assert_eq!(strip.scroll_direction(at(10.0)), 0.0);
        strip.scrolls = true;
        assert_eq!(strip.scroll_direction(at(10.0)), -1.0);
        assert_eq!(strip.scroll_direction(at(100.0)), 0.0);
        assert_eq!(strip.scroll_direction(at(460.0)), 1.0);
    }

    /// A 600x100 window at `x` showing `strip()`.
    fn window(id: WindowId, x: f32) -> Placed {
        Placed {
            viewport: ViewportId::from_hash_of(id),
            window: id,
            content: Some(rect(x, 0.0, x + 600.0, 100.0)),
            strip: strip(),
        }
    }

    fn at(x: f32, y: f32) -> Option<(WindowId, Pos2)> {
        let source = window(1, 0.0);
        let windows = [source.clone(), window(2, 700.0)];
        locate(egui::pos2(x, y), &source, &windows)
    }

    #[test]
    fn own_strip_is_found_first() {
        assert_eq!(at(10.0, 10.0), Some((1, egui::pos2(10.0, 10.0))));
    }

    #[test]
    fn another_window_s_strip_is_found_through_global_coordinates() {
        assert_eq!(at(780.0, 10.0), Some((2, egui::pos2(80.0, 10.0))));
    }

    #[test]
    fn outside_every_strip_there_is_no_target() {
        assert_eq!(at(10.0, 60.0), None);
        assert_eq!(at(780.0, 60.0), None);
        assert_eq!(at(650.0, 10.0), None);
    }

    #[test]
    fn a_point_is_free_only_when_every_window_is_known_and_misses_it() {
        let windows = [window(1, 0.0), window(2, 700.0)];
        assert!(free_of_windows(egui::pos2(650.0, 50.0), &windows));
        assert!(!free_of_windows(egui::pos2(100.0, 50.0), &windows));
        assert!(!free_of_windows(egui::pos2(800.0, 50.0), &windows));
        let mut hidden = windows.clone();
        hidden[1].content = None;
        assert!(!free_of_windows(egui::pos2(650.0, 50.0), &hidden));
    }

    #[test]
    fn source_window_hides_what_lies_behind_it() {
        let source = window(1, 0.0);
        let hit = locate(egui::pos2(100.0, 60.0), &source, &[window(2, 0.0)]);
        assert_eq!(hit, None);
    }
}
