//! Design system controls the dialogs share: text fields, labelled switches, choices, progress and notices.

use super::icons::Icon;
use crate::theme;
use eframe::egui::style::WidgetVisuals;
use eframe::egui::{
    Align2, ComboBox, Frame, Label, ProgressBar, Rect, Response, RichText, Sense, Stroke, TextEdit,
    TextStyle, Ui, vec2,
};
use egui_theme::theme::{BOX_RADIUS, CONTROL_HEIGHT, GAP};
use egui_theme::widgets::{self, Button, Kind, Segment, segmented, toggle};

const NOTICE_ICON: f32 = 16.0;
const BUSY_SIZE: f32 = 16.0;
const SWITCH_WIDTH: f32 = 36.0;
pub const PROGRESS_HEIGHT: f32 = 8.0;
/// Padding of a segment, the space between two and the track's inset, as the segmented control has them.
const SEGMENT_PADDING: f32 = 16.0;
const SEGMENT_SPACING: f32 = 2.0;
const SEGMENT_MIN_WIDTH: f32 = 32.0;
const TRACK_INSET: f32 = 6.0;

/// A text field of control height with its text centred.
pub fn field(edit: TextEdit<'_>) -> TextEdit<'_> {
    edit.min_size(vec2(0.0, CONTROL_HEIGHT))
        .align(Align2::LEFT_CENTER)
}

/// A field with the search icon on its left.
pub fn search_field<'a>(ui: &Ui, edit: TextEdit<'a>) -> TextEdit<'a> {
    let color = theme::dim();
    let icon = egui_theme::icons::image(ui.ctx(), Icon::SEARCH, NOTICE_ICON).tint(color);
    field(edit.prefix(icon))
}

/// The main action of a dialog.
pub fn primary(label: &str) -> Button<'_> {
    Button::new(label).kind(Kind::Primary)
}

/// A switch with its name beside it; clicking the name flips it too.
pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let font = TextStyle::Body.resolve(ui.style());
    let text = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font, theme::text());
    // Sized up front, so that a wrapping row moves the switch and its name together.
    let size = vec2(SWITCH_WIDTH + GAP + text.size().x, CONTROL_HEIGHT);
    let layout = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        let mut response = toggle(ui, on, name);
        // Painted, not a `Label`: the toggle already carries the name, and a screen reader
        // should not meet it twice.
        let (rect, label) = ui.allocate_exact_size(text.size(), Sense::CLICK);
        ui.painter().galley(rect.min, text, theme::text());
        if label.clicked() {
            *on = !*on;
            response.mark_changed();
        }
        response
    })
    .inner
}

/// Exclusive choices as a segmented control, or as a wrapping row of toggle buttons when the track
/// does not fit. True when another one was picked.
pub fn choice<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    if track_width(ui, options) > ui.max_rect().width() {
        return buttons(ui, value, options);
    }
    let segments: Vec<Segment<'_, T>> = options
        .iter()
        .map(|&(option, name)| Segment::new(option, name))
        .collect();
    let Some(picked) = segmented(ui, *value, &segments) else {
        return false;
    };
    *value = picked;
    true
}

fn track_width<T>(ui: &Ui, options: &[(T, &str)]) -> f32 {
    let font = TextStyle::Button.resolve(ui.style());
    let segments = options.iter().map(|(_, name)| {
        let text = ui
            .painter()
            .layout_no_wrap((*name).to_owned(), font.clone(), theme::text());
        (text.size().x + SEGMENT_PADDING).max(SEGMENT_MIN_WIDTH)
    });
    let gaps = SEGMENT_SPACING * options.len().saturating_sub(1) as f32;
    segments.sum::<f32>() + gaps + TRACK_INSET
}

fn buttons<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for &(option, name) in options {
            let button = Button::new(name).selected(*value == option);
            if ui.add(button).clicked() && *value != option {
                *value = option;
                changed = true;
            }
        }
    });
    changed
}

/// A bar in the accent colour; say the progress in words beside it.
pub fn progress(ui: &mut Ui, fraction: f32) {
    let bar = ProgressBar::new(fraction)
        .desired_height(PROGRESS_HEIGHT)
        .corner_radius(PROGRESS_HEIGHT / 2.0)
        .fill(theme::accent());
    ui.add(bar);
}

/// A drop-down list with the chevron of the icon set instead of egui's triangle.
pub fn combo(id: &str) -> ComboBox<'static> {
    ComboBox::from_id_salt(id).icon(chevron)
}

fn chevron(ui: &Ui, rect: Rect, visuals: &WidgetVisuals, _open: bool) {
    let side = rect.width().max(rect.height());
    let area = Rect::from_center_size(rect.center(), vec2(side, side));
    egui_theme::icons::image(ui.ctx(), Icon::CHEVRON_DOWN, side)
        .tint(visuals.fg_stroke.color)
        .paint_at(ui, area);
}

/// The turning circle for work of unknown length.
pub fn busy(ui: &mut Ui) {
    widgets::busy(ui, BUSY_SIZE);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warning,
    Error,
}

/// A bordered box with an icon and a message.
pub fn notice(ui: &mut Ui, tone: Tone, text: &str) {
    let colors = egui_theme::theme::colors(ui.ctx());
    let (icon, ink, edge) = match tone {
        Tone::Info => (Icon::INFO, colors.dim, colors.border),
        Tone::Warning => (Icon::WARNING, colors.warning, colors.warning),
        Tone::Error => (Icon::ERROR, colors.error_text, colors.error_text),
    };
    Frame::new()
        .fill(colors.panel)
        .stroke(Stroke::new(1.0, edge))
        .corner_radius(BOX_RADIUS)
        .inner_margin(super::CONTENT_PADDING)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let size = vec2(NOTICE_ICON, NOTICE_ICON);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                super::icons::glyph(ui, rect, icon, ink);
                ui.add(Label::new(RichText::new(text).color(colors.text)).wrap());
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_switch_is_named_once_and_its_painted_name_flips_it() {
        let mut harness = Harness::new_ui_state(
            |ui, on: &mut bool| {
                switch(ui, on, "Recursive");
            },
            false,
        );
        let toggle = harness.get_by_role_and_label(Role::Switch, "Recursive");
        let beside = toggle.rect().right_center() + vec2(GAP + 4.0, 0.0);
        harness.drag_at(beside);
        harness.drop_at(beside);
        harness.run();
        assert!(*harness.state());
        assert_eq!(harness.query_all_by_label("Recursive").count(), 1);
    }
}
