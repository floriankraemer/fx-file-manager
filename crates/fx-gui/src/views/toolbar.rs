use super::icons::{self, Icon, lucide};
use super::machine_chip;
use super::path_bar::{self, Outcome};
use super::with_shortcut;
use crate::action::Action;
use crate::command::{Command, hint};
use crate::theme;
use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, Layout, Rect, Role, ScrollArea, Sense, TextEdit,
    TextStyle, Ui, WidgetInfo, pos2, vec2,
};
use egui_theme::theme::{CONTROL_HEIGHT, CONTROL_RADIUS, GAP};
use egui_theme::widgets::{self, Button};
use fx_app::{Explorer, Tab, breadcrumbs, t};
use fx_core::Location;

pub use super::path_bar::PathEdit;

/// Height of every control in the toolbar row.
const CRUMB_HEIGHT: f32 = CONTROL_HEIGHT;
const FILTER_WIDTH: f32 = 200.0;
const ICON_PT: f32 = 16.0;
/// Room the breadcrumbs leave free, so there is always somewhere to click to type a path.
const EDIT_MIN_WIDTH: f32 = 32.0;

pub fn show(
    ui: &mut Ui,
    explorer: &mut Explorer,
    path_edit: &mut Option<PathEdit>,
    actions: &mut Vec<Action>,
) {
    if path_edit.as_ref().is_some_and(|e| e.is_stale(explorer)) {
        end_edit(explorer, path_edit);
    }
    ui.horizontal(|ui| {
        nav_buttons(ui, explorer);
        widgets::bar_separator(ui);

        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            filter_field(ui, explorer.active_mut());
            ui.with_layout(Layout::left_to_right(egui::Align::Center), |ui| {
                path_area(ui, explorer, path_edit, actions);
            });
        });
    });
}

/// Back, forward, up and refresh.
fn nav_buttons(ui: &mut Ui, explorer: &mut Explorer) {
    let (can_back, can_forward, can_up) = {
        let tab = explorer.active();
        (tab.can_back(), tab.can_forward(), tab.can_up())
    };
    ui.spacing_mut().item_spacing.x = 2.0;
    if nav_button(ui, lucide::BACK, can_back, "tip.back", Command::Back) {
        explorer.back();
    }
    if nav_button(
        ui,
        lucide::FORWARD,
        can_forward,
        "tip.forward",
        Command::Forward,
    ) {
        explorer.forward();
    }
    if nav_button(ui, lucide::UP, can_up, "tip.up", Command::Up) {
        explorer.up();
    }
    if nav_button(ui, Icon::REFRESH, true, "tip.refresh", Command::Refresh) {
        explorer.refresh();
    }
    ui.spacing_mut().item_spacing.x = GAP;
}

/// An icon button; `key` names it for assistive tech and the tooltip.
fn nav_button(ui: &mut Ui, icon: Icon, enabled: bool, key: &'static str, command: Command) -> bool {
    let shortcut = hint(command);
    let button = with_shortcut(Button::icon_only(icon, t(key)), &shortcut);
    ui.add_enabled(enabled, button).clicked()
}

/// The quick filter: a search field with the search icon and, once filled, a clear button.
fn filter_field(ui: &mut Ui, tab: &mut Tab) {
    let mut filter = tab.filter().to_owned();
    let color = egui_theme::theme::colors(ui.ctx()).dim;
    let search = egui_theme::icons::image(ui.ctx(), Icon::SEARCH, ICON_PT).tint(color);
    let mut edit = TextEdit::singleline(&mut filter)
        .hint_text(t("filter.hint"))
        .align(Align2::LEFT_CENTER)
        .min_size(vec2(FILTER_WIDTH, CONTROL_HEIGHT))
        .desired_width(FILTER_WIDTH)
        .prefix(search);
    let filled = !tab.filter().is_empty();
    if filled {
        // Keeps the text clear of the button painted over the field's right end.
        edit = edit.suffix(egui::Atom::custom(
            egui::IdSalt::new("clear-room"),
            vec2(ICON_PT, ICON_PT),
        ));
    }
    let response = ui.add(edit);
    if filled && clear_button(ui, response.rect) {
        tab.set_filter("");
    } else if response.changed() {
        tab.set_filter(&filter);
    }
}

fn clear_button(ui: &mut Ui, field: Rect) -> bool {
    let center = pos2(field.right() - GAP - ICON_PT / 2.0, field.center().y);
    let area = Rect::from_center_size(center, vec2(ICON_PT + GAP, ICON_PT + GAP));
    let response = ui.interact(area, ui.scope_id().with("clear-filter"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, t("search.clear")));
    let colors = egui_theme::theme::colors(ui.ctx());
    let color = if response.hovered() {
        colors.text
    } else {
        colors.dim
    };
    icons::glyph(ui, area, Icon::CANCEL, color);
    widgets::focus_ring(ui, &response, CONTROL_RADIUS);
    response.on_hover_text(t("search.clear")).clicked()
}

/// Breadcrumbs, or the path field while the user types.
fn path_area(
    ui: &mut Ui,
    explorer: &mut Explorer,
    path_edit: &mut Option<PathEdit>,
    actions: &mut Vec<Action>,
) {
    ui.spacing_mut().item_spacing.x = 2.0;
    if let Some(edit) = path_edit {
        match path_bar::show(ui, explorer, edit) {
            Outcome::Editing => return,
            Outcome::Cancel => {}
            Outcome::Go(path) => explorer.navigate(path),
            Outcome::Typed(text) => explorer.navigate_input(&text),
        }
        end_edit(explorer, path_edit);
        return;
    }
    machine_chip::show(ui, explorer, CRUMB_HEIGHT, actions);
    let goto = scrolled_crumbs(ui, &crumb_items(explorer));
    // The rest of the breadcrumb area: click to type a path.
    let rest = vec2(ui.available_width().max(0.0), CRUMB_HEIGHT);
    let (_, resp) = ui.allocate_exact_size(rest, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, t("tip.edit_path")));
    let resp = resp
        .on_hover_cursor(CursorIcon::Text)
        .on_hover_text(t("tip.edit_path"));
    if resp.clicked() {
        // A session left over from a window closed mid-edit must not serve old folders.
        explorer.end_path_suggestions();
        *path_edit = Some(PathEdit::new(explorer));
    }
    if let Some(location) = goto {
        explorer.navigate(location);
    }
}

fn end_edit(explorer: &mut Explorer, path_edit: &mut Option<PathEdit>) {
    *path_edit = None;
    explorer.end_path_suggestions();
}

/// The crumbs, cut off at the front when they do not fit, so the current folder stays visible.
fn scrolled_crumbs(ui: &mut Ui, items: &[(String, Location)]) -> Option<Location> {
    ScrollArea::horizontal()
        .id_salt("crumbs")
        .max_width((ui.available_width() - EDIT_MIN_WIDTH).max(0.0))
        .stick_to_right(true)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| ui.horizontal(|ui| crumbs(ui, items)).inner)
        .inner
}

/// The segments of the active tab's location, after the machine chip on a remote one.
fn crumb_items(explorer: &Explorer) -> Vec<(String, Location)> {
    let tab = explorer.active();
    match tab.location() {
        Location::Remote(_) => explorer
            .tab_breadcrumbs(tab)
            .into_iter()
            .map(|crumb| (crumb.label, Location::Remote(crumb.location)))
            .collect(),
        Location::Local(path) => breadcrumbs(path)
            .into_iter()
            .map(|(label, path)| (label, Location::Local(path)))
            .collect(),
    }
}

/// The clickable path segments; returns the location of the one clicked.
fn crumbs(ui: &mut Ui, items: &[(String, Location)]) -> Option<Location> {
    let last = items.len().saturating_sub(1);
    let mut goto = None;
    for (i, (label, location)) in items.iter().enumerate() {
        if crumb(ui, label, i == last) {
            goto = Some(location.clone());
        }
        if i != last {
            crumb_separator(ui);
        }
    }
    goto
}

fn crumb_separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ICON_PT, CRUMB_HEIGHT), Sense::hover());
    icons::glyph(ui, rect, lucide::CHEVRON_RIGHT, theme::dim());
}

/// One clickable breadcrumb: filled on hover, the current folder in the strong colour.
fn crumb(ui: &mut Ui, label: &str, current: bool) -> bool {
    let font = TextStyle::Body.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme::text());
    let size = vec2(
        (galley.size().x + 2.0 * GAP).max(CRUMB_HEIGHT),
        CRUMB_HEIGHT,
    );
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let color = if current {
        ui.visuals().strong_text_color()
    } else {
        theme::text()
    };
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(CONTROL_RADIUS), theme::panel_hi());
    }
    widgets::focus_ring(ui, &resp, CONTROL_RADIUS);
    let text_pos = rect.center() - galley.size() / 2.0;
    ui.painter()
        .galley_with_override_text_color(text_pos, galley, color);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
#[path = "toolbar_tests.rs"]
mod tests;
