//! The one menu-entry convention: every menu entry is built with these helpers.
//!
//! Menu bar menus, context menus and popups all use `item`, `check` and `radio`, so entries look
//! identical wherever they appear.
//! Never use `ui.checkbox`, `ui.radio` or a bare `Button` inside a menu.

use super::icons::{Icon, lucide};
use eframe::egui::containers::menu::SubMenuButton;
use eframe::egui::epaint::RectShape;
use eframe::egui::{
    self, Color32, CornerRadius, Label, Response, RichText, Shape, Style, Ui, pos2, vec2,
};
use egui_theme::theme::{self as design, GAP};
use egui_theme::widgets::{MENU_GAP, MENU_ITEM_HEIGHT, MenuItem};

/// Narrowest menu, without the 4 px frame padding on each side.
const MIN_WIDTH: f32 = 212.0;
/// Horizontal padding of an entry, as the design system's menu entries have it.
const PADDING: f32 = 8.0;
const ICON_PT: f32 = 16.0;
/// Radius of a hovered or selected entry.
const RADIUS: u8 = 4;

/// Style for the top-level menu bar buttons: ghost buttons of control height.
pub fn bar_style(style: &mut Style) {
    egui::containers::menu::menu_style(style);
    style.spacing.button_padding = vec2(12.0, 6.0);
}

/// A menu entry with a right-aligned shortcut hint. Returns true when clicked.
pub fn item(ui: &mut Ui, icon: Icon, label: &str, shortcut: &str, enabled: bool) -> bool {
    entry(ui, icon, label, shortcut, enabled).clicked()
}

/// An entry that can be highlighted, returning its response so the caller can scroll to or click it.
pub fn item_at(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    shortcut: &str,
    enabled: bool,
    selected: bool,
) -> Response {
    let fill = ui.painter().add(Shape::Noop);
    let response = entry(ui, icon, label, shortcut, enabled);
    if selected {
        let color = design::colors(ui.ctx()).selected_bg;
        let shape = RectShape::filled(response.rect, CornerRadius::same(RADIUS), color);
        ui.painter().set(fill, shape);
    }
    response
}

/// An entry led by a dot of `color`, as tab groups are listed.
pub fn dot_item(
    ui: &mut Ui,
    color: Color32,
    label: &str,
    shortcut: &str,
    selected: bool,
) -> Response {
    let response = item_at(ui, lucide::BLANK, label, shortcut, true, selected);
    let center = pos2(
        response.rect.left() + PADDING + ICON_PT / 2.0,
        response.rect.center().y,
    );
    ui.painter().circle_filled(center, 5.0, color);
    response
}

/// An entry that opens a menu of its own beside it.
pub fn submenu(ui: &mut Ui, icon: Icon, label: &str, content: impl FnOnce(&mut Ui)) {
    let image =
        egui_theme::icons::image(ui.ctx(), icon, ICON_PT).tint(design::colors(ui.ctx()).text);
    ui.spacing_mut().item_spacing.y = MENU_GAP;
    ui.scope(|ui| {
        let style = ui.style_mut();
        style.spacing.button_padding = vec2(PADDING, 0.0);
        style.spacing.icon_spacing = GAP;
        style.spacing.interact_size.y = MENU_ITEM_HEIGHT;
        ui.set_min_width(MIN_WIDTH);
        SubMenuButton::new((image, label)).ui(ui, content);
    });
}

/// A small dimmed caption over a block of entries.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        // egui gives a row no height while a popup measures itself; without this the popup comes
        // out too short and scrolls its last entries out of reach.
        ui.set_min_height(MENU_ITEM_HEIGHT);
        ui.add_space(PADDING);
        let color = design::colors(ui.ctx()).dim;
        let text = RichText::new(text).small().color(color);
        ui.add(Label::new(text).truncate());
    });
}

/// A checkable entry; the caller toggles its state when this returns true.
pub fn check(ui: &mut Ui, label: &str, checked: bool) -> bool {
    item(ui, mark(checked), label, "", true)
}

/// A radio entry; the caller applies the choice when this returns true.
pub fn radio(ui: &mut Ui, label: &str, selected: bool) -> bool {
    item(ui, mark(selected), label, "", true)
}

fn mark(on: bool) -> Icon {
    if on { Icon::APPLY } else { lucide::BLANK }
}

fn entry(ui: &mut Ui, icon: Icon, label: &str, shortcut: &str, enabled: bool) -> Response {
    ui.spacing_mut().item_spacing = vec2(0.0, MENU_GAP);
    // The design system's entry fills all the width it is offered. While the menu measures itself,
    // offer the narrowest width, so that only a longer label widens it.
    if ui.is_sizing_pass() {
        ui.set_max_width(MIN_WIDTH);
    }
    ui.set_min_width(MIN_WIDTH);
    let mut entry = MenuItem::new(icon, label);
    if !shortcut.is_empty() {
        entry = entry.shortcut(shortcut);
    }
    let response = ui.add_enabled(enabled, entry);
    announce_hint(ui, &response, label, shortcut);
    response
}

/// The design system's entry names only its label; the hint beside it is information too.
fn announce_hint(ui: &Ui, response: &Response, label: &str, shortcut: &str) {
    if shortcut.is_empty() {
        return;
    }
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(format!("{label} {shortcut}"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn an_entry_announces_its_shortcut_and_only_then_more_than_its_label() {
        let harness = Harness::new_ui(|ui| {
            item(ui, Icon::APPLY, "Copy", "Ctrl+C", true);
            item(ui, Icon::APPLY, "Paste", "", true);
        });
        assert!(harness.query_by_label("Copy Ctrl+C").is_some());
        assert!(harness.query_by_label("Paste").is_some());
    }
}
