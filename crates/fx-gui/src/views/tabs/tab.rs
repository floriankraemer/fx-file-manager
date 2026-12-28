//! One tab: title cut off with an ellipsis when narrow, and a close button.

use crate::command::{Command, tip};
use crate::theme;
use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, Label, Layout, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, TextStyle, Ui, UiBuilder,
};

const LEFT_PADDING: f32 = 12.0;
const RIGHT_PADDING: f32 = 6.0;
/// Between the title and the close button.
const SPACING: f32 = 6.0;
const CLOSE_PADDING: egui::Vec2 = egui::vec2(4.0, 2.0);
const CLOSE: &str = "×";
/// Diameter of the dot that shows the colour of the server behind a tab.
const DOT: f32 = 8.0;

fn text_width(ui: &Ui, style: TextStyle, text: &str) -> f32 {
    let font = style.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    galley.size().x.ceil()
}

/// The width at which a tab shows its whole title.
pub fn natural_width(ui: &Ui, title: &str, dot: bool) -> f32 {
    let close = text_width(ui, TextStyle::Button, CLOSE) + 2.0 * CLOSE_PADDING.x;
    let dot = if dot { DOT + SPACING } else { 0.0 };
    LEFT_PADDING + dot + text_width(ui, TextStyle::Body, title) + SPACING + close + RIGHT_PADDING
}

pub struct Look<'a> {
    pub title: &'a str,
    pub selected: bool,
    /// The colour of the server a remote tab is on.
    pub dot: Option<Color32>,
    /// Shown on hover when the title is cut off.
    pub full_path: Option<String>,
}

/// Draws a tab filling `rect`, clickable and draggable over its whole frame.
/// Returns its response and whether its close button was clicked.
pub fn show(ui: &mut Ui, rect: Rect, id_salt: u64, look: Look<'_>) -> (Response, bool) {
    let builder = UiBuilder::new()
        .id_salt(("tab", id_salt))
        .max_rect(rect)
        .sense(Sense::click_and_drag());
    let inner = ui.scope_builder(builder, |ui| {
        ui.expand_to_include_rect(rect);
        paint_frame(ui, rect, look.selected);
        contents(ui, rect, &look)
    });
    let response = match look.full_path {
        Some(path) => inner.response.on_hover_text(path),
        None => inner.response,
    };
    (response, inner.inner)
}

fn paint_frame(ui: &Ui, rect: Rect, selected: bool) {
    let (fill, stroke) = if selected {
        (theme::bg(), Stroke::new(1.0, theme::accent()))
    } else {
        (theme::panel_hi(), Stroke::NONE)
    };
    let corners = CornerRadius {
        nw: 4,
        ne: 4,
        sw: 0,
        se: 0,
    };
    ui.painter()
        .rect(rect, corners, fill, stroke, StrokeKind::Inside);
}

/// Title and close button; returns whether the close button was clicked.
fn contents(ui: &mut Ui, rect: Rect, look: &Look<'_>) -> bool {
    let mut area = rect;
    area.min.x += LEFT_PADDING;
    area.max.x -= RIGHT_PADDING;
    let layout = Layout::right_to_left(Align::Center);
    let mut ui = ui.new_child(UiBuilder::new().max_rect(area).layout(layout));
    ui.spacing_mut().item_spacing.x = SPACING;
    let close = close_button(&mut ui);
    let color = if look.selected {
        theme::accent_text()
    } else {
        theme::text()
    };
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        if let Some(dot) = look.dot {
            paint_dot(ui, dot);
        }
        // Not selectable: a selectable label senses clicks and would swallow the tab's own click.
        let label = Label::new(RichText::new(look.title).color(color))
            .selectable(false)
            .truncate()
            .show_tooltip_when_elided(false);
        ui.add(label);
    });
    close
}

fn paint_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(DOT, DOT), Sense::hover());
    ui.painter().circle_filled(rect.center(), DOT / 2.0, color);
}

fn close_button(ui: &mut Ui) -> bool {
    ui.scope(|ui| {
        ui.style_mut().spacing.button_padding = CLOSE_PADDING;
        ui.add(Button::new(CLOSE).frame_when_inactive(false))
    })
    .inner
    .on_hover_text(tip("tip.close_tab", Command::CloseTab))
    .clicked()
}
