//! Building blocks shared by every modal: the frame, its button row and the default-button focus.

use super::CONTENT_PADDING;
use super::controls;
use eframe::egui::{
    self, Align, Context, Frame, Id, Key, Layout, Modal, TextEdit, Ui,
    text::{CCursor, CCursorRange},
};

const WIDTH: f32 = 380.0;

pub fn modal(ctx: &Context, id: &str, content: impl FnOnce(&mut Ui) -> bool) -> bool {
    modal_sized(ctx, id, WIDTH, content)
}

/// A modal whose content is `width` wide, or narrower when the window is.
pub fn modal_sized(
    ctx: &Context,
    id: &str,
    width: f32,
    content: impl FnOnce(&mut Ui) -> bool,
) -> bool {
    let modal = Modal::new(Id::unique(id)).frame(frame(ctx));
    let response = modal.show(ctx, |ui| {
        ui.set_width(fit_width(width, ui.ctx().content_rect().width()));
        content(ui)
    });
    response.inner || response.should_close()
}

/// Narrower than asked in a narrow window, keeping a margin around the padded frame.
pub(super) fn fit_width(width: f32, window: f32) -> f32 {
    width.min(window - 4.0 * f32::from(CONTENT_PADDING))
}

/// The frame of a modal: the popup look with the shared content padding.
pub fn frame(ctx: &Context) -> Frame {
    Frame::popup(&ctx.global_style()).inner_margin(CONTENT_PADDING)
}

/// Whether a single-line field was left with Enter, not by Tab or a click elsewhere.
pub fn entered(ui: &Ui, response: &egui::Response) -> bool {
    response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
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
    let edit = TextEdit::singleline(text)
        .id(id)
        .desired_width(f32::INFINITY);
    let mut out = controls::field(edit).show(ui);
    let _ = out.response.response.clone().labelled_by(label);
    if std::mem::take(fresh) {
        out.response.request_focus();
        let end = select_chars.unwrap_or_else(|| text.chars().count());
        out.state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(end))));
        out.state.store(ui.ctx(), id);
    }
    let submit = entered(ui, &out.response);
    if submit {
        out.response.request_focus();
    }
    submit
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Margin;
    use eframe::egui::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_modal_and_its_padding_fit_a_narrow_window() {
        assert_eq!(fit_width(WIDTH, 1000.0), WIDTH);
        let narrow = fit_width(WIDTH, 300.0);
        assert!(narrow > 200.0 && narrow + 2.0 * f32::from(CONTENT_PADDING) < 300.0);
    }

    #[test]
    fn a_field_is_entered_by_enter_and_not_by_leaving_it() {
        let mut harness = Harness::new_ui_state(
            |ui, state: &mut (String, bool)| {
                let label = ui.label("name").id;
                let response = ui.text_edit_singleline(&mut state.0).labelled_by(label);
                state.1 |= entered(ui, &response);
                let _ = ui.button("elsewhere");
            },
            Default::default(),
        );
        let field = |h: &Harness<'_, (String, bool)>| {
            h.get_by_role(Role::TextInput).focus();
        };
        field(&harness);
        harness.run();
        harness.key_press(Key::A);
        harness.key_press(Key::Tab);
        harness.run();
        assert!(!harness.state().1);
        field(&harness);
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();
        assert!(harness.state().1);
    }

    #[test]
    fn modals_use_the_shared_content_padding() {
        let ctx = Context::default();
        assert_eq!(frame(&ctx).inner_margin, Margin::same(12));
    }
}
