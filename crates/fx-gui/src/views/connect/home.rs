//! The first screen of the Connect dialog: the connection types, and a search over saved servers, SSH hosts and URLs.

use super::kinds;
use crate::theme;
use crate::views::icons::{self, Glyph};
use eframe::egui::{
    Frame, Id, Key, Label, Modifiers, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke,
    TextEdit, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use fx_app::{ConnectRow, ConnectRowKind, ConnectTarget, Explorer, FormDraft, FormKind, t, tr};

const TILE_HEIGHT: f32 = 52.0;
const TILE_GAP: f32 = 8.0;
const ROW_HEIGHT: f32 = 40.0;
const ROW_PAD: f32 = 8.0;
const ICON: f32 = 16.0;
const LIST_HEIGHT: f32 = 220.0;

const TYPES: [FormKind; 5] = [
    FormKind::Ssh,
    FormKind::Ftp,
    FormKind::GoogleDrive,
    FormKind::WebDav,
    FormKind::S3,
];

const KEY_HINTS: [(&[&str], &str); 5] = [
    (
        &["connect.key.up", "connect.key.down"],
        "connect.keys.navigate",
    ),
    (&["connect.key.enter"], "connect.keys.connect"),
    (
        &["connect.key.ctrl", "connect.key.enter"],
        "connect.keys.new_tab",
    ),
    (&["connect.key.delete"], "connect.keys.remove"),
    (&["connect.key.escape"], "connect.keys.close"),
];

pub struct Home {
    query: String,
    selected: usize,
    fresh: bool,
    /// Scroll the selected row into view; set by the keys, so the mouse wheel is not fought.
    reveal: bool,
}

impl Home {
    pub fn new() -> Self {
        Self {
            query: String::new(),
            selected: 0,
            fresh: true,
            reveal: false,
        }
    }
}

pub enum Pick {
    Stay,
    Close,
    Form(Box<FormDraft>),
    /// An SMB share: Windows connects it through the network folder dialog.
    Network(Option<String>),
}

#[derive(Default)]
struct Keys {
    up: bool,
    down: bool,
    enter: bool,
    new_tab: bool,
    delete: bool,
}

fn search_id() -> Id {
    Id::unique("connect-search")
}

pub fn show(ui: &mut Ui, explorer: &mut Explorer, home: &mut Home) -> Pick {
    let keys = take_keys(ui, home.query.is_empty());
    let rows = rows(explorer, &home.query);
    home.selected = home.selected.min(rows.len().saturating_sub(1));
    move_selection(home, &keys, rows.len());
    ui.label(RichText::new(t("connect.new_connection")).color(theme::dim()));
    if let Some(pick) = tiles(ui) {
        return pick;
    }
    ui.add_space(8.0);
    ui.label(RichText::new(t("connect.open_server")).color(theme::dim()));
    search(ui, home);
    let clicked = list(ui, explorer, home, &rows);
    ui.add_space(8.0);
    key_hints(ui);
    decide(explorer, home, &rows, &keys, clicked)
}

fn rows(explorer: &mut Explorer, query: &str) -> Vec<ConnectRow> {
    let mut rows = explorer.connect_rows(query);
    if !cfg!(windows) {
        rows.retain(|row| !matches!(row.target, ConnectTarget::NetworkShare(_)));
    }
    rows
}

/// Takes the navigation keys before the text field sees them, while the search field has the focus.
/// Delete only removes a recent while the field is empty, so it still edits the text otherwise.
fn take_keys(ui: &Ui, query_empty: bool) -> Keys {
    if !ui.memory(|m| m.has_focus(search_id())) {
        return Keys::default();
    }
    ui.input_mut(|i| Keys {
        up: i.consume_key(Modifiers::NONE, Key::ArrowUp),
        down: i.consume_key(Modifiers::NONE, Key::ArrowDown),
        new_tab: i.consume_key(Modifiers::COMMAND, Key::Enter),
        enter: i.consume_key(Modifiers::NONE, Key::Enter),
        delete: query_empty && i.consume_key(Modifiers::NONE, Key::Delete),
    })
}

fn move_selection(home: &mut Home, keys: &Keys, len: usize) {
    let last = len.saturating_sub(1);
    let next = match (keys.up, keys.down) {
        (_, true) => (home.selected + 1).min(last),
        (true, false) => home.selected.saturating_sub(1),
        (false, false) => return,
    };
    if next != home.selected {
        home.selected = next;
        home.reveal = true;
    }
}

fn tiles(ui: &mut Ui) -> Option<Pick> {
    let mut kinds_shown: Vec<Option<FormKind>> = TYPES.into_iter().map(Some).collect();
    if cfg!(windows) {
        kinds_shown.push(None);
    }
    let width = (ui.available_width() - 2.0 * TILE_GAP) / 3.0;
    let mut pick = None;
    ui.spacing_mut().item_spacing = vec2(TILE_GAP, TILE_GAP);
    ui.horizontal_wrapped(|ui| {
        pick = kinds_shown
            .into_iter()
            .find(|kind| tile(ui, width, *kind))
            .map(picked_tile);
    });
    pick
}

fn picked_tile(kind: Option<FormKind>) -> Pick {
    kind.map_or(Pick::Network(None), |kind| {
        Pick::Form(Box::new(FormDraft::new(kind)))
    })
}

fn tile(ui: &mut Ui, width: f32, kind: Option<FormKind>) -> bool {
    let (title, subtitle, glyph) = match kind {
        Some(kind) => (
            kinds::title(kind),
            kinds::subtitle(kind),
            kinds::glyph(kind),
        ),
        None => (
            t("connect.kind.smb"),
            t("connect.kind.smb_sub"),
            Glyph::Network,
        ),
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, TILE_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
    let fill = if response.hovered() || response.has_focus() {
        theme::panel_hi()
    } else {
        theme::bg()
    };
    ui.painter().rect(
        rect,
        6,
        fill,
        Stroke::new(1.0, theme::border()),
        eframe::egui::StrokeKind::Inside,
    );
    paint_entry(ui, rect, glyph, title, subtitle, false);
    response.clicked()
}

/// An icon on the left, a title and a dim second line.
fn paint_entry(ui: &mut Ui, rect: Rect, glyph: Glyph, title: &str, detail: &str, selected: bool) {
    let icon = Rect::from_center_size(
        pos2(rect.left() + ROW_PAD + ICON / 2.0, rect.center().y),
        vec2(ICON, ICON),
    );
    let ink = if selected {
        theme::selection_text()
    } else {
        theme::text()
    };
    icons::glyph(ui, icon, glyph, ink);
    let text = Rect::from_min_max(
        pos2(icon.right() + 10.0, rect.top() + 4.0),
        pos2(rect.right() - ROW_PAD, rect.bottom() - 4.0),
    );
    ui.scope_builder(UiBuilder::new().max_rect(text), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(Label::new(RichText::new(title).color(ink)).truncate());
        let dim = if selected { ink } else { theme::dim() };
        ui.add(Label::new(RichText::new(detail).small().color(dim)).truncate());
    });
}

fn search(ui: &mut Ui, home: &mut Home) {
    let response = ui.add(
        TextEdit::singleline(&mut home.query)
            .id(search_id())
            .hint_text(t("connect.search_hint"))
            .desired_width(f32::INFINITY),
    );
    if response.changed() {
        home.selected = 0;
        home.reveal = true;
    }
    if std::mem::take(&mut home.fresh) {
        response.request_focus();
    }
}

/// The result rows; returns the index of the one clicked.
fn list(ui: &mut Ui, explorer: &Explorer, home: &mut Home, rows: &[ConnectRow]) -> Option<usize> {
    if rows.is_empty() {
        ui.label(RichText::new(t("connect.no_servers")).color(theme::dim()));
        return None;
    }
    let mut clicked = None;
    ScrollArea::vertical()
        .max_height(LIST_HEIGHT)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let mut group = None;
            for (index, row) in rows.iter().enumerate() {
                let heading = group_heading(row.kind);
                if heading != group {
                    group = heading;
                    heading.into_iter().for_each(|h| group_label(ui, h));
                }
                let response = result_row(ui, explorer, row, index == home.selected);
                if index == home.selected && home.reveal {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    clicked = Some(index);
                }
            }
        });
    home.reveal = false;
    clicked
}

fn group_heading(kind: ConnectRowKind) -> Option<&'static str> {
    match kind {
        ConnectRowKind::Recent => Some(t("connect.group.recent")),
        ConnectRowKind::Saved => Some(t("connect.group.saved")),
        ConnectRowKind::SshHost => Some(t("connect.group.ssh")),
        ConnectRowKind::Direct | ConnectRowKind::Url => None,
    }
}

fn group_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().strong().color(theme::dim()));
}

fn row_title(row: &ConnectRow) -> String {
    match row.kind {
        ConnectRowKind::Direct => tr("connect.row_direct", &[("host", &row.title)]),
        ConnectRowKind::Url => tr("connect.row_url", &[("address", &row.title)]),
        _ => row.title.clone(),
    }
}

fn result_row(ui: &mut Ui, explorer: &Explorer, row: &ConnectRow, selected: bool) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let title = row_title(row);
    response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, selected, &title));
    if selected {
        ui.painter().rect_filled(rect, 4, theme::selection_bg());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 4, theme::panel_hi());
    }
    let glyph = explorer
        .connect_row_kind(row)
        .map_or(Glyph::Network, kinds::glyph);
    paint_entry(ui, rect, glyph, &title, &row.detail, selected);
    response
}

fn key_hints(ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        for (keys, action) in KEY_HINTS {
            for key in keys {
                key_chip(ui, t(key));
            }
            ui.label(RichText::new(t(action)).small().color(theme::dim()));
            ui.add_space(6.0);
        }
    });
}

fn key_chip(ui: &mut Ui, text: &str) {
    Frame::new()
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(3)
        .inner_margin(vec2(4.0, 0.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().monospace().color(theme::dim()));
        });
}

/// What the keys or a click on a row ask for.
fn decide(
    explorer: &mut Explorer,
    home: &Home,
    rows: &[ConnectRow],
    keys: &Keys,
    clicked: Option<usize>,
) -> Pick {
    if let Some(index) = clicked {
        return rows
            .get(index)
            .map_or(Pick::Stay, |row| activate(explorer, row, false));
    }
    if keys.delete {
        forget_recent(explorer, rows.get(home.selected));
        return Pick::Stay;
    }
    if keys.enter || keys.new_tab {
        return rows
            .get(home.selected)
            .map_or(Pick::Stay, |row| activate(explorer, row, keys.new_tab));
    }
    Pick::Stay
}

fn forget_recent(explorer: &mut Explorer, row: Option<&ConnectRow>) {
    let Some(row) = row.filter(|row| row.kind == ConnectRowKind::Recent) else {
        return;
    };
    if let ConnectTarget::Server(id) = &row.target {
        explorer.forget_recent_server(id);
    }
}

fn activate(explorer: &mut Explorer, row: &ConnectRow, new_tab: bool) -> Pick {
    match &row.target {
        ConnectTarget::Server(id) => {
            explorer.open_server(id, new_tab);
            Pick::Close
        }
        ConnectTarget::Draft(draft) => {
            Pick::Form(Box::new(FormDraft::from_server_draft(draft.clone())))
        }
        ConnectTarget::NetworkShare(share) => Pick::Network(Some(share.clone())),
    }
}
