//! A group's chip, and the line under the group's tabs.

use crate::theme;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Align2, Color32, FontId, Galley, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2,
};
use fx_app::{TabGroup, t};
use std::sync::Arc;

const HEIGHT: f32 = 20.0;
const PADDING: f32 = 8.0;
/// Longer names are cut off.
const MAX_WIDTH: f32 = 140.0;
/// Side of the square of a group without a name.
const SQUARE: f32 = 16.0;
const FONT_SIZE: f32 = 12.5;
/// The default font has no bold face, so the name is painted twice this far apart.
const BOLD: f32 = 0.6;
const LINE: f32 = 2.0;
/// How much shorter than the chip the line under a lone chip is on each side.
const LINE_INSET: f32 = 4.0;

/// The name of `group` as shown in lists, menus and to assistive tech.
pub fn display_name(group: &TabGroup) -> &str {
    if group.name.is_empty() {
        t("tab_group.unnamed")
    } else {
        &group.name
    }
}

fn galley(ui: &Ui, name: &str, color: Color32) -> Arc<Galley> {
    let font = FontId::proportional(FONT_SIZE);
    let mut job = LayoutJob::simple_singleline(name.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(MAX_WIDTH - 2.0 * PADDING);
    ui.painter().layout_job(job)
}

pub fn width(ui: &Ui, group: &TabGroup) -> f32 {
    if group.name.is_empty() {
        return SQUARE;
    }
    galley(ui, &group.name, Color32::PLACEHOLDER)
        .size()
        .x
        .ceil()
        + 2.0 * PADDING
}

/// Draws the chip, `width` wide, centered on the height of `slot`.
pub fn show(ui: &mut Ui, slot: Rect, group: &TabGroup) -> Response {
    let named = !group.name.is_empty();
    let height = if named { HEIGHT } else { SQUARE };
    let rect = Rect::from_center_size(slot.center(), vec2(slot.width(), height));
    let id = ui.scope_id().with(("chip", group.id));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, display_name(group)));
    let corner = if named { 6.0 } else { 4.0 };
    let fill = theme::group_color(group.color);
    ui.painter().rect_filled(rect, corner, fill);
    if named {
        paint_name(ui, rect, group);
    }
    response
}

fn paint_name(ui: &Ui, rect: Rect, group: &TabGroup) {
    let ink = theme::group_ink(group.color);
    let galley = galley(ui, &group.name, ink);
    let at = Align2::CENTER_CENTER
        .align_size_within_rect(galley.size(), rect)
        .min;
    ui.painter().galley(at, galley.clone(), ink);
    ui.painter().galley(at + vec2(BOLD, 0.0), galley, ink);
}

/// Paints the group's line along the bottom of `row`: from the chip to the last tab shown,
/// or a short one under a chip that stands alone.
pub fn underline(ui: &Ui, row: Rect, chip: Rect, last: Rect, group: &TabGroup) {
    let alone = chip == last;
    let (left, right) = if alone {
        (chip.left() + LINE_INSET, chip.right() - LINE_INSET)
    } else {
        (chip.left(), last.right())
    };
    let line = Rect::from_min_max(pos2(left, row.bottom() - LINE), pos2(right, row.bottom()));
    let corner = if alone { 1.0 } else { 0.0 };
    ui.painter()
        .rect_filled(line, corner, theme::group_color(group.color));
}
