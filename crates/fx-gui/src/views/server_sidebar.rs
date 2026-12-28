//! The rows of the sidebar's Servers group: saved servers, unsaved live ones and the roots of Google Drive accounts.

use super::icons::{self, Icon, lucide};
use super::{server_look, server_menu};
use crate::action::Action;
use crate::theme;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{Color32, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use fx_app::{Explorer, GroupColor, Liveness, ServerEntry, ServerRoot, t};
use fx_core::{Location, RemoteLocation, RemotePath, ServerId};

const INDENT: f32 = 16.0;
const CHEVRON_W: f32 = 12.0;
const ICON: f32 = 16.0;
const COLOR_DOT: f32 = 8.0;
const COLOR_SLOT: f32 = 12.0;
const STATE_SLOT: f32 = 20.0;
const LIVE_DOT: f32 = 6.0;
const ADD_SIZE: f32 = 20.0;

/// What a click in the group asks of the sidebar.
pub enum Event {
    Open(ServerId),
    OpenRoot(RemoteLocation),
}

/// Everything the rows of one server need besides their rectangle.
struct RowLook<'a> {
    label: &'a str,
    depth: usize,
    icon: Option<Icon>,
    folder: bool,
    color: Option<Color32>,
    /// `Some(expanded)` when the row has a chevron.
    chevron: Option<bool>,
    selected: bool,
    hovered: bool,
    liveness: Option<Liveness>,
}

/// The rows below the group heading; `events` receives the click, `actions` what the menus raise.
pub fn rows(
    ui: &mut Ui,
    explorer: &Explorer,
    events: &mut Option<Event>,
    actions: &mut Vec<Action>,
) {
    for entry in explorer.server_entries() {
        server_row(ui, explorer, &entry, events, actions);
        if entry.roots.is_empty() || !expanded(ui, &entry.id) {
            continue;
        }
        for root in &entry.roots {
            root_row(ui, explorer, root, events);
        }
    }
}

fn server_row(
    ui: &mut Ui,
    explorer: &Explorer,
    entry: &ServerEntry,
    events: &mut Option<Event>,
    actions: &mut Vec<Action>,
) {
    let (rect, resp) = allocate(ui, explorer);
    let chevron = (!entry.roots.is_empty()).then(|| expanded(ui, &entry.id));
    let look = RowLook {
        label: &entry.name,
        depth: 0,
        icon: Some(server_look::glyph(entry.kind, entry.icon.as_deref())),
        folder: false,
        color: server_look::color(entry.color.as_deref()),
        chevron,
        selected: selected(explorer, entry),
        hovered: resp.hovered(),
        liveness: Some(entry.liveness),
    };
    paint(ui, rect, &look);
    let resp = resp.on_hover_text(state_text(entry.liveness));
    let on_chevron = chevron.is_some()
        && resp
            .interact_pointer_pos()
            .is_some_and(|p| p.x < rect.left() + 4.0 + CHEVRON_W + 1.0);
    if resp.clicked() && on_chevron {
        toggle(ui, &entry.id);
    } else if opens(explorer, &resp) {
        *events = Some(Event::Open(entry.id.clone()));
    }
    resp.context_menu(|ui| server_menu::show(ui, explorer, &entry.id, actions));
}

fn root_row(ui: &mut Ui, explorer: &Explorer, root: &ServerRoot, events: &mut Option<Event>) {
    let (rect, resp) = allocate(ui, explorer);
    let look = RowLook {
        label: root.label,
        depth: 1,
        icon: None,
        folder: true,
        color: None,
        chevron: None,
        selected: active_remote(explorer).is_some_and(|r| within(r, &root.location)),
        hovered: resp.hovered(),
        liveness: None,
    };
    paint(ui, rect, &look);
    if opens(explorer, &resp) {
        *events = Some(Event::OpenRoot(root.location.clone()));
    }
}

fn allocate(ui: &mut Ui, explorer: &Explorer) -> (Rect, eframe::egui::Response) {
    let height = theme::row_height(22.0, explorer.settings().tree_font_size);
    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click())
}

fn opens(explorer: &Explorer, resp: &eframe::egui::Response) -> bool {
    if explorer.settings().tree_single_click {
        resp.clicked()
    } else {
        resp.double_clicked()
    }
}

fn active_remote(explorer: &Explorer) -> Option<&RemoteLocation> {
    match explorer.active().location() {
        Location::Remote(remote) => Some(remote),
        Location::Local(_) => None,
    }
}

/// Whether `active` is on the server of `entry` and, for a Drive account, outside its roots.
fn selected(explorer: &Explorer, entry: &ServerEntry) -> bool {
    let Some(active) = active_remote(explorer) else {
        return false;
    };
    active.server == entry.id && !entry.roots.iter().any(|r| within(active, &r.location))
}

/// Whether `location` is the folder `root` or lies below it on the same server.
fn within(location: &RemoteLocation, root: &RemoteLocation) -> bool {
    location.server == root.server && path_within(&location.path, &root.path)
}

fn path_within(path: &RemotePath, root: &RemotePath) -> bool {
    let mut parts = path.components();
    root.components().all(|part| parts.next() == Some(part))
}

fn expanded_key(ui: &Ui, id: &ServerId) -> eframe::egui::Id {
    ui.make_persistent_id(("server-expanded", id))
}

fn expanded(ui: &Ui, id: &ServerId) -> bool {
    ui.data(|d| d.get_temp(expanded_key(ui, id)))
        .unwrap_or(true)
}

fn toggle(ui: &Ui, id: &ServerId) {
    let open = expanded(ui, id);
    ui.data_mut(|d| d.insert_temp(expanded_key(ui, id), !open));
}

fn state_text(liveness: Liveness) -> &'static str {
    match liveness {
        Liveness::Live => t("sidebar.server_live"),
        Liveness::Connecting => t("sidebar.server_connecting"),
        Liveness::Lost => t("sidebar.server_lost"),
        Liveness::Idle => t("sidebar.server_idle"),
    }
}

fn paint(ui: &Ui, rect: Rect, look: &RowLook<'_>) {
    let fill = if look.selected {
        theme::selected()
    } else if look.hovered {
        theme::panel_hi()
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 6.0, fill);
    if look.selected {
        let ring = Stroke::new(1.0, theme::accent().gamma_multiply(0.45));
        painter.rect_stroke(rect.shrink(0.5), 6.0, ring, StrokeKind::Inside);
    }
    let x0 = rect.left() + 4.0 + look.depth as f32 * INDENT;
    paint_chevron(ui, rect, x0, look.chevron);
    let icon_x = paint_color_dot(ui, rect, x0 + CHEVRON_W + 2.0, look);
    let icon = Rect::from_center_size(pos2(icon_x + ICON / 2.0, rect.center().y), vec2(ICON, ICON));
    paint_icon(ui, icon, look);
    paint_state(ui, rect, look.liveness);
    let right = rect.right()
        - if look.liveness.is_some() {
            STATE_SLOT
        } else {
            4.0
        };
    paint_label(ui, rect, (icon_x + ICON + 6.0, right), look.label);
}

fn paint_chevron(ui: &Ui, rect: Rect, x0: f32, chevron: Option<bool>) {
    let Some(expanded) = chevron else {
        return;
    };
    let glyph = if expanded {
        Icon::CHEVRON_DOWN
    } else {
        lucide::CHEVRON_RIGHT
    };
    let slot = Rect::from_min_size(pos2(x0, rect.top()), vec2(CHEVRON_W, rect.height()));
    let area = Rect::from_center_size(slot.center(), vec2(ICON, ICON));
    icons::glyph(ui, area, glyph, theme::dim());
}

/// Returns where the icon starts: the dot's slot stays free on rows without a colour, so icons line up.
fn paint_color_dot(ui: &Ui, rect: Rect, x: f32, look: &RowLook<'_>) -> f32 {
    if look.depth > 0 {
        return x;
    }
    if let Some(color) = look.color {
        let center = pos2(x + COLOR_SLOT / 2.0, rect.center().y);
        ui.painter().circle_filled(center, COLOR_DOT / 2.0, color);
    }
    x + COLOR_SLOT + 2.0
}

fn paint_icon(ui: &Ui, icon: Rect, look: &RowLook<'_>) {
    if look.folder {
        return icons::paint_folder(ui, icon, look.label, false);
    }
    if let Some(glyph) = look.icon {
        icons::glyph(ui, icon, glyph, theme::text());
    }
}

/// A dot while the server is live, the warning icon once its connection is lost.
fn paint_state(ui: &Ui, rect: Rect, liveness: Option<Liveness>) {
    let Some(liveness) = liveness else {
        return;
    };
    let center = pos2(rect.right() - STATE_SLOT / 2.0, rect.center().y);
    match liveness {
        Liveness::Live => {
            let green = theme::group_color(GroupColor::Green);
            ui.painter().circle_filled(center, LIVE_DOT / 2.0, green);
        }
        Liveness::Connecting => {
            ui.painter()
                .circle_filled(center, LIVE_DOT / 2.0, theme::dim());
        }
        Liveness::Lost => {
            let area = Rect::from_center_size(center, vec2(ICON - 2.0, ICON - 2.0));
            icons::glyph(ui, area, Icon::WARNING, theme::error());
        }
        Liveness::Idle => {}
    }
}

fn paint_label(ui: &Ui, rect: Rect, span: (f32, f32), label: &str) {
    let (x, right) = span;
    let color = theme::text();
    let mut job = LayoutJob::simple_singleline(
        label.to_owned(),
        theme::tree_style().resolve(ui.style()),
        color,
    );
    job.wrap = TextWrapping::truncate_at_width((right - 4.0 - x).max(0.0));
    let galley = ui.painter().layout_job(job);
    let at = pos2(x, rect.center().y - galley.size().y / 2.0);
    ui.painter().with_clip_rect(rect).galley(at, galley, color);
}

/// The "+" at the right edge of the group heading `row`. Returns true when it was clicked.
pub fn add_button(ui: &mut Ui, row: Rect) -> bool {
    let slot = Rect::from_center_size(
        pos2(ui.max_rect().right() - ADD_SIZE / 2.0 - 4.0, row.center().y),
        vec2(ADD_SIZE, ADD_SIZE),
    );
    let id = ui.scope_id().with("add-server");
    let resp = ui
        .interact(slot, id, Sense::click())
        .on_hover_text(t("sidebar.add_server"));
    if resp.hovered() {
        ui.painter().rect_filled(slot, 4.0, theme::selected());
    }
    let color = if resp.hovered() {
        theme::text()
    } else {
        theme::dim()
    };
    let glyph = Rect::from_center_size(slot.center(), vec2(ICON - 2.0, ICON - 2.0));
    icons::glyph(ui, glyph, lucide::PLUS, color);
    resp.clicked()
}
