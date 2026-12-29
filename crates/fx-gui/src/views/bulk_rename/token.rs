//! A template text field with the token picker next to it.

use eframe::egui::{
    Context, Id, Popup, TextEdit, Ui,
    text::{CCursor, CCursorRange},
};
use fx_app::bulk_rename::TOKENS;
use fx_app::t;

use super::widgets::icon_button;
use crate::views::controls;
use crate::views::icons::lucide;
use crate::views::menu;
use egui_theme::theme::CONTROL_HEIGHT;

/// True when the text changed, by typing or by a picked token.
pub(super) fn template_field(ui: &mut Ui, id: Id, text: &mut String) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - CONTROL_HEIGHT - ui.spacing().item_spacing.x).max(40.0);
        let edit = TextEdit::singleline(text).id(id).desired_width(width);
        let edit = controls::field(edit).show(ui);
        changed |= edit.response.changed();
        let picker = icon_button(ui, lucide::BRACES, t("bulk_rename.ui.insert_token"), true);
        Popup::menu(&picker).show(|ui| changed |= token_menu(ui, id, text));
    });
    changed
}

fn token_menu(ui: &mut Ui, id: Id, text: &mut String) -> bool {
    for (token, description) in TOKENS {
        let label = format!("{token}   {}", t(description));
        if !menu::item(ui, lucide::BRACES, &label, "", true) {
            continue;
        }
        insert_at_cursor(ui.ctx(), id, text, token);
        ui.close();
        return true;
    }
    false
}

fn insert_at_cursor(ctx: &Context, id: Id, text: &mut String, token: &str) {
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    let length = text.chars().count();
    let at = state
        .cursor
        .char_range()
        .map_or(length, |range| usize::from(range.primary.index).min(length));
    let byte = text
        .char_indices()
        .nth(at)
        .map_or(text.len(), |(byte, _)| byte);
    text.insert_str(byte, token);
    let end = CCursor::new(at + token.chars().count());
    state.cursor.set_char_range(Some(CCursorRange::one(end)));
    state.store(ctx, id);
}
