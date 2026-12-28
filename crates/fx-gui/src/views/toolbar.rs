use super::icons::{self, Icon, lucide};
use super::machine_chip;
use super::path_bar::{self, Outcome};
use crate::action::Action;
use crate::command::{Command, tip};
use crate::theme;
use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::{
    CursorIcon, Layout, Response, RichText, Role, ScrollArea, Sense, Stroke, TextStyle, Ui,
    WidgetInfo, vec2,
};
use fx_app::{Explorer, Tab, breadcrumbs, t};
use fx_core::Location;

pub use super::path_bar::PathEdit;

/// Height of every control in the toolbar row.
const CRUMB_HEIGHT: f32 = 28.0;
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
        // Buttons, filter field and breadcrumbs share one height.
        ui.spacing_mut().interact_size.y = CRUMB_HEIGHT;
        nav_buttons(ui, explorer);
        ui.separator();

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
    if nav_button(ui, lucide::BACK, can_back, t("tip.back"))
        .on_hover_text(tip("tip.back", Command::Back))
        .clicked()
    {
        explorer.back();
    }
    if nav_button(ui, lucide::FORWARD, can_forward, t("tip.forward"))
        .on_hover_text(tip("tip.forward", Command::Forward))
        .clicked()
    {
        explorer.forward();
    }
    if nav_button(ui, lucide::UP, can_up, t("tip.up"))
        .on_hover_text(tip("tip.up", Command::Up))
        .clicked()
    {
        explorer.up();
    }
    if nav_button(ui, Icon::REFRESH, true, t("tip.refresh"))
        .on_hover_text(tip("tip.refresh", Command::Refresh))
        .clicked()
    {
        explorer.refresh();
    }
}

/// A flat icon button; `label` names it for assistive tech.
fn nav_button(ui: &mut Ui, glyph: Icon, enabled: bool, label: &str) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, CRUMB_HEIGHT), sense);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, theme::panel_hi());
    }
    let color = if enabled {
        theme::text()
    } else {
        theme::dim().gamma_multiply(0.6)
    };
    icons::glyph(ui, rect, glyph, color);
    resp
}

fn filter_field(ui: &mut Ui, tab: &mut Tab) {
    let mut filter = tab.filter().to_owned();
    let edit = egui::TextEdit::singleline(&mut filter)
        .hint_text(t("filter.hint"))
        .align(egui::Align2::LEFT_CENTER)
        .desired_width(160.0);
    if ui.add(edit).changed() {
        tab.set_filter(&filter);
    }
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
            ui.label(RichText::new("›").color(theme::dim()));
        }
    }
    goto
}

/// One clickable breadcrumb: padded, highlighted and underlined on hover, accent when current.
fn crumb(ui: &mut Ui, label: &str, current: bool) -> bool {
    let font = TextStyle::Body.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme::text());
    let size = vec2((galley.size().x + 12.0).max(CRUMB_HEIGHT), CRUMB_HEIGHT);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let color = match (current, hovered) {
        (true, _) => theme::accent_text(),
        (false, true) => theme::header_text(),
        (false, false) => theme::text(),
    };
    let painter = ui.painter();
    if hovered {
        painter.rect_filled(rect, 3.0, theme::panel_hi());
    }
    let text_pos = rect.center() - galley.size() / 2.0;
    painter.galley(text_pos, galley.clone(), color);
    if hovered {
        let y = text_pos.y + galley.size().y;
        painter.hline(
            text_pos.x..=text_pos.x + galley.size().x,
            y,
            Stroke::new(1.0, color),
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
#[path = "toolbar_tests.rs"]
mod tests;
