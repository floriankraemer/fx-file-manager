//! The background of a list or side bar row, with the design system's hover and selected looks.

use crate::theme as app_theme;
use eframe::egui::{CornerRadius, Painter, Rect, Stroke, StrokeKind, Ui};
use egui_theme::theme::{self, CONTROL_RADIUS};

/// Paints the fill of a row and, when selected, its accent outline.
pub(super) fn background(ui: &Ui, painter: &Painter, rect: Rect, selected: bool, hovered: bool) {
    let colors = theme::colors(ui.ctx());
    let corners = CornerRadius::same(CONTROL_RADIUS);
    if selected {
        let edge = Stroke::new(1.0, colors.accent);
        painter.rect(
            rect,
            corners,
            app_theme::selected(),
            edge,
            StrokeKind::Inside,
        );
    } else if hovered {
        painter.rect_filled(rect, corners, colors.hi);
    }
}

/// The colour of text and icons on a row whose normal colour is `plain`.
pub(super) fn text(ui: &Ui, selected: bool, plain: eframe::egui::Color32) -> eframe::egui::Color32 {
    let colors = theme::colors(ui.ctx());
    // A theme with its own `selected` fill keeps the normal text colour on it.
    if selected && app_theme::selected() == colors.selected_bg {
        return colors.selected_text;
    }
    plain
}
