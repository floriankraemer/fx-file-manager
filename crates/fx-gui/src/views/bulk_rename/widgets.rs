//! Small controls shared by the parts of the bulk rename dialog.

use crate::theme;
use crate::views::icons::{self, Glyph};
use eframe::egui::{Response, RichText, Sense, Ui, vec2};

pub(super) const ICON_BUTTON: f32 = 22.0;

/// A glyph button; a disabled one is painted dim and does not react.
pub(super) fn icon_button(ui: &mut Ui, glyph: Glyph, tip: &str, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(ICON_BUTTON, ICON_BUTTON), sense);
    let hot = enabled && response.hovered();
    if hot {
        ui.painter().rect_filled(rect, 4.0, theme::panel_hi());
    }
    let color = if hot { theme::text() } else { theme::dim() };
    let color = if enabled {
        color
    } else {
        color.gamma_multiply(0.4)
    };
    icons::glyph(ui, rect, glyph, color);
    response.on_hover_text(tip)
}

/// Segmented choice that wraps in a narrow panel. True when the value changed.
pub(super) fn choice<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for (option, label) in options {
            changed |= ui.selectable_value(value, *option, *label).changed();
        }
    });
    changed
}

pub(super) fn dim(text: &str) -> RichText {
    RichText::new(text).color(theme::dim())
}
