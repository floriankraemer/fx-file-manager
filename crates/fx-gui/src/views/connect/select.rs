//! A drop-down whose entries look like the rows of the server list: an icon, a title and a dim second line.

use crate::theme;
use crate::views::icons::{self, Icon};
use eframe::egui::{
    Align, Label, Layout, Popup, Rect, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, WidgetInfo, pos2, vec2,
};
use egui_theme::theme::CONTROL_RADIUS;
use egui_theme::widgets::focus_ring;

pub const ROW_HEIGHT: f32 = 40.0;
const ROW_PAD: f32 = 8.0;
const ICON: f32 = 16.0;
const MENU_HEIGHT: f32 = 260.0;

pub struct Entry<'a> {
    pub glyph: Icon,
    pub title: &'a str,
    pub detail: &'a str,
}

/// The closed box shows `placeholder`; returns the index of the entry picked from the open list.
pub fn dropdown(ui: &mut Ui, placeholder: &str, entries: &[Entry]) -> Option<usize> {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, placeholder));
    paint_box(ui, rect, placeholder, response.hovered());
    focus_ring(ui, &response, CONTROL_RADIUS);
    let mut picked = None;
    Popup::menu(&response).width(rect.width()).show(|ui| {
        ScrollArea::vertical()
            .max_height(MENU_HEIGHT)
            .show(ui, |ui| picked = list(ui, entries));
    });
    picked
}

fn paint_box(ui: &mut Ui, rect: Rect, placeholder: &str, lit: bool) {
    let colors = egui_theme::theme::colors(ui.ctx());
    let edge = if lit { colors.control } else { colors.border };
    ui.painter().rect(
        rect,
        CONTROL_RADIUS,
        colors.hi,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    let chevron = Rect::from_center_size(
        pos2(rect.right() - ROW_PAD - ICON / 2.0, rect.center().y),
        vec2(ICON, ICON),
    );
    icons::glyph(ui, chevron, Icon::CHEVRON_DOWN, theme::dim());
    let text = Rect::from_min_max(
        pos2(rect.left() + ROW_PAD, rect.top()),
        pos2(chevron.left() - ROW_PAD, rect.bottom()),
    );
    ui.scope_builder(UiBuilder::new().max_rect(text), |ui| {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let label = Label::new(RichText::new(placeholder).color(theme::dim()));
            ui.add(label.truncate().selectable(false));
        });
    });
}

fn list(ui: &mut Ui, entries: &[Entry]) -> Option<usize> {
    let mut picked = None;
    for (index, entry) in entries.iter().enumerate() {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::MenuItem, true, entry.title));
        if response.hovered() {
            ui.painter().rect_filled(rect, 4, theme::panel_hi());
        }
        paint_entry(ui, rect, entry, false);
        if response.clicked() {
            picked = Some(index);
        }
    }
    picked
}

/// An icon on the left, a title and a dim second line.
pub fn paint_entry(ui: &mut Ui, rect: Rect, entry: &Entry, selected: bool) {
    let icon = Rect::from_center_size(
        pos2(rect.left() + ROW_PAD + ICON / 2.0, rect.center().y),
        vec2(ICON, ICON),
    );
    let ink = if selected {
        theme::selection_text()
    } else {
        theme::text()
    };
    icons::glyph(ui, icon, entry.glyph, ink);
    let text = Rect::from_min_max(
        pos2(icon.right() + 10.0, rect.top() + 4.0),
        pos2(rect.right() - ROW_PAD, rect.bottom() - 4.0),
    );
    ui.scope_builder(UiBuilder::new().max_rect(text), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(
            Label::new(RichText::new(entry.title).color(ink))
                .truncate()
                .selectable(false),
        );
        let dim = if selected { ink } else { theme::dim() };
        ui.add(
            Label::new(RichText::new(entry.detail).small().color(dim))
                .truncate()
                .selectable(false),
        );
    });
}
