//! Capacity of a drive in the sidebar: a thin bar under its row and the free space at the row's right edge.

use super::icons::{self, Glyph};
use crate::theme;
use eframe::egui::{Painter, Rect, Response, Sense, Ui, pos2, vec2};
use fx_app::{SpaceInfo, format_size, tr};

const BAR_HEIGHT: f32 = 3.0;
const BAR_GAP: f32 = 3.0;
const WARNING_SIZE: f32 = 14.0;
const TEXT_GAP: f32 = 6.0;

fn free_text(space: SpaceInfo) -> String {
    tr("places.free", &[("size", &format_size(space.free))])
}

pub(super) fn tooltip(space: SpaceInfo) -> String {
    tr(
        "places.free_of",
        &[
            ("free", &format_size(space.free)),
            ("total", &format_size(space.total)),
        ],
    )
}

/// Paints the free space right-aligned in `row`, preceded by a warning icon when the drive is low.
/// Returns the left edge of what it painted, which the row's label must stay clear of.
pub(super) fn paint_text(ui: &Ui, painter: &Painter, row: Rect, space: SpaceInfo) -> f32 {
    let color = if space.is_low() {
        theme::error()
    } else {
        theme::dim()
    };
    let font = theme::tree_style().resolve(ui.style());
    let galley = painter.layout_no_wrap(free_text(space), font, color);
    let x = row.right() - 6.0 - galley.size().x;
    painter.galley(
        pos2(x, row.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    if !space.is_low() {
        return x - TEXT_GAP;
    }
    let icon = Rect::from_center_size(
        pos2(x - TEXT_GAP - WARNING_SIZE / 2.0, row.center().y),
        vec2(16.0, 16.0),
    );
    icons::glyph(ui, icon, Glyph::Warning, color);
    icon.left() - TEXT_GAP
}

/// Lays out and paints the bar below `row`, starting at `left` (the folder icon). The tooltip sits on the bar too.
pub(super) fn bar(ui: &mut Ui, row: Rect, left: f32, space: SpaceInfo) -> Response {
    let height = BAR_HEIGHT + BAR_GAP;
    let (slot, resp) = ui.allocate_exact_size(vec2(row.width(), height), Sense::hover());
    let track = Rect::from_min_max(
        pos2(left, slot.top()),
        pos2(row.right() - 8.0, slot.top() + BAR_HEIGHT),
    );
    let fill_to = track.left() + track.width() * space.used_fraction();
    let fill = Rect::from_min_max(track.min, pos2(fill_to, track.bottom()));
    let color = if space.is_low() {
        theme::error()
    } else {
        theme::accent()
    };
    let radius = BAR_HEIGHT / 2.0;
    ui.painter().rect_filled(track, radius, theme::border());
    ui.painter().rect_filled(fill, radius, color);
    resp.on_hover_text(tooltip(space))
}
