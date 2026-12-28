//! The scrolling part of the strip and the arrow buttons beside it.

use crate::theme;
use crate::views::icons::{self, Icon, lucide};
use crate::views::tab_drag;
use eframe::egui::scroll_area::{ScrollAreaOutput, ScrollBarVisibility, ScrollSource};
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    Rect, Response, Role, ScrollArea, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use fx_app::{WindowId, t};

/// Space between the items of the strip.
pub const GAP: f32 = 6.0;
/// Side of the square buttons of the strip.
pub const BUTTON: f32 = 28.0;
/// How far one click on an arrow scrolls.
const STEP: f32 = super::layout::MIN_TAB_WIDTH + GAP;

/// A button square at the strip's height whose right edge is at `right`.
pub fn button_rect(row: Rect, right: f32) -> Rect {
    Rect::from_min_size(pos2(right - BUTTON, row.top()), vec2(BUTTON, BUTTON))
}

/// Shows `content`, `width` points wide, in `view`; it gets the top left corner to draw at.
pub fn scroll_area(
    ui: &mut Ui,
    view: Rect,
    window: WindowId,
    width: f32,
    content: impl FnOnce(&mut Ui, Rect),
) -> ScrollAreaOutput<()> {
    let mut child = ui.new_child(UiBuilder::new().max_rect(view));
    // The wheel scrolls the strip without Shift.
    child.style_mut().always_scroll_the_only_direction = true;
    ScrollArea::horizontal()
        .id_salt(("tab-strip", window))
        .auto_shrink(false)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .scroll_source(ScrollSource::MOUSE_WHEEL)
        .show(&mut child, |ui| {
            let size = vec2(width, view.height());
            let (area, _) = ui.allocate_exact_size(size, Sense::hover());
            let step = tab_drag::take_scroll(ui.ctx());
            ui.scroll_with_delta_animation(vec2(-step, 0.0), ScrollAnimation::none());
            content(ui, area);
        })
}

/// The two arrows around the scrolled `output`.
pub fn arrows(ui: &mut Ui, left: Rect, right: Rect, output: &ScrollAreaOutput<()>) {
    let max = output.content_size.x - output.inner_rect.width();
    let offset = output.state.clamped_offset().x;
    let back = offset > 0.5;
    if arrow(ui, left, lucide::CHEVRON_LEFT, back, t("tabs.scroll_left")).clicked() {
        tab_drag::request_scroll(ui.ctx(), -STEP);
    }
    let more = offset < max - 0.5;
    if arrow(
        ui,
        right,
        lucide::CHEVRON_RIGHT,
        more,
        t("tabs.scroll_right"),
    )
    .clicked()
    {
        tab_drag::request_scroll(ui.ctx(), STEP);
    }
}

/// A flat icon button; `label` names it for assistive tech and the tooltip.
pub fn arrow(ui: &mut Ui, rect: Rect, glyph: Icon, enabled: bool, label: &str) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let id = ui.scope_id().with(("strip-button", label));
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    if enabled && response.hovered() {
        ui.painter().rect_filled(rect, 4.0, theme::panel_hi());
    }
    let color = if enabled {
        theme::text()
    } else {
        theme::text().gamma_multiply(0.35)
    };
    icons::glyph(ui, rect, glyph, color);
    response.on_hover_text(label)
}
