//! The chip in front of a remote tab's breadcrumbs: protocol icon, server name and the server menu.

use super::icons::{self, Icon};
use super::{server_look, server_menu};
use crate::action::Action;
use crate::theme;
use eframe::egui::{
    Color32, CornerRadius, Galley, Popup, Rect, Role, Sense, Stroke, StrokeKind, TextStyle, Ui,
    WidgetInfo, pos2, vec2,
};
use egui_theme::theme::{CONTROL_RADIUS, GAP};
use egui_theme::widgets::focus_ring;
use fx_app::{Explorer, Liveness, t};
use std::sync::Arc;

const ICON: f32 = 16.0;
const PADDING: f32 = 12.0;
const DOT: f32 = 8.0;

/// Draws the chip of the active tab, if it is a remote one; clicking it opens the server menu.
pub fn show(ui: &mut Ui, explorer: &Explorer, height: f32, actions: &mut Vec<Action>) {
    let Some(chip) = explorer.machine_chip(explorer.active()) else {
        return;
    };
    let icon = explorer
        .server(&chip.server)
        .and_then(|profile| profile.icon.as_deref());
    let glyph = server_look::glyph(chip.kind, icon);
    let color = server_look::color(chip.color.as_deref());
    let galley = ui.painter().layout_no_wrap(
        chip.name.clone(),
        TextStyle::Body.resolve(ui.style()),
        theme::text(),
    );
    let lead = if color.is_some() { DOT + GAP } else { 0.0 };
    let state = if chip.liveness == Liveness::Lost {
        ICON + GAP
    } else {
        0.0
    };
    let width = 2.0 * PADDING + lead + ICON + GAP + galley.size().x + state + GAP + ICON;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, t("servers.chip_menu")));
    let colors = egui_theme::theme::colors(ui.ctx());
    let edge = if resp.hovered() {
        colors.control
    } else {
        colors.border
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(CONTROL_RADIUS),
        colors.hi,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    focus_ring(ui, &resp, CONTROL_RADIUS);
    paint(ui, rect, (glyph, color), &galley, state > 0.0);
    let resp = resp.on_hover_text(t("servers.chip_menu"));
    Popup::menu(&resp).show(|ui| server_menu::show(ui, explorer, &chip.server, actions));
}

fn paint(
    ui: &Ui,
    rect: Rect,
    (glyph, color): (Icon, Option<Color32>),
    galley: &Arc<Galley>,
    lost: bool,
) {
    let y = rect.center().y;
    let mut x = rect.left() + PADDING;
    if let Some(color) = color {
        ui.painter()
            .circle_filled(pos2(x + DOT / 2.0, y), DOT / 2.0, color);
        x += DOT + GAP;
    }
    let slot = |x: f32| Rect::from_center_size(pos2(x + ICON / 2.0, y), vec2(ICON, ICON));
    icons::glyph(ui, slot(x), glyph, theme::text());
    x += ICON + GAP;
    ui.painter().galley(
        pos2(x, y - galley.size().y / 2.0),
        galley.clone(),
        theme::text(),
    );
    x += galley.size().x + GAP;
    if lost {
        icons::glyph(ui, slot(x), Icon::WARNING, theme::error());
        x += ICON + GAP;
    }
    icons::glyph(ui, slot(x), Icon::CHEVRON_DOWN, theme::dim());
}
