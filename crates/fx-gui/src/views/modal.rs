//! Building blocks shared by every modal: the frame, its button row and the default-button focus.

use super::CONTENT_PADDING;
use eframe::egui::{
    self, Align, Context, Frame, Id, Key, Layout, Modal, TextEdit, Ui,
    text::{CCursor, CCursorRange},
};

const WIDTH: f32 = 380.0;

pub fn modal(ctx: &Context, id: &str, content: impl FnOnce(&mut Ui) -> bool) -> bool {
    let modal = Modal::new(Id::unique(id)).frame(frame(ctx));
    let response = modal.show(ctx, |ui| {
        let margins = 4.0 * f32::from(CONTENT_PADDING);
        ui.set_width(WIDTH.min(ui.ctx().content_rect().width() - margins));
        content(ui)
    });
    response.inner || response.should_close()
}

/// The frame of a modal: the popup look with the shared content padding.
pub fn frame(ctx: &Context) -> Frame {
    Frame::popup(&ctx.global_style()).inner_margin(CONTENT_PADDING)
}

/// Right-aligned button row; the closure adds buttons in right-to-left order (primary first).
pub fn button_row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(8.0);
    ui.with_layout(Layout::right_to_left(Align::Center), add);
}

/// Focuses `response` once, while nothing else holds the focus, so Enter triggers the default button.
pub fn default_focus(ui: &Ui, response: &egui::Response) {
    if ui.memory(|m| m.focused().is_none()) {
        response.request_focus();
    }
}

/// A name field that grabs focus and pre-selects `select_chars` characters (all if `None`) when fresh.
/// Returns true when Enter was pressed in it.
pub fn name_field(
    ui: &mut Ui,
    text: &mut String,
    fresh: &mut bool,
    select_chars: Option<usize>,
    label: Id,
) -> bool {
    let id = ui.make_persistent_id("name-field");
    let mut out = TextEdit::singleline(text)
        .id(id)
        .desired_width(f32::INFINITY)
        .show(ui);
    let _ = out.response.response.clone().labelled_by(label);
    if std::mem::take(fresh) {
        out.response.request_focus();
        let end = select_chars.unwrap_or_else(|| text.chars().count());
        out.state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(end))));
        out.state.store(ui.ctx(), id);
    }
    let submit = out.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if submit {
        out.response.request_focus();
    }
    submit
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Margin;

    #[test]
    fn modals_use_the_shared_content_padding() {
        let ctx = Context::default();
        assert_eq!(frame(&ctx).inner_margin, Margin::same(12));
    }
}
