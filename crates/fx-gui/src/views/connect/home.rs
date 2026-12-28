//! The first screen of the Connect dialog: a drop-down of connection types and of SSH hosts, and a search over saved servers, SSH hosts and URLs.

use super::kinds;
use super::select::{self, Entry};
use crate::theme;
use crate::views::controls;
use crate::views::icons::lucide;
use crate::views::modal::button_row;
use eframe::egui::{
    Id, Key, Modifiers, Response, RichText, Role, ScrollArea, Sense, TextEdit, Ui, WidgetInfo, vec2,
};
use egui_theme::widgets::Button;
use fx_app::{ConnectRow, ConnectRowKind, ConnectTarget, Explorer, FormDraft, FormKind, t, tr};

const ROW_HEIGHT: f32 = select::ROW_HEIGHT;
const LIST_HEIGHT: f32 = 220.0;

const TYPES: [FormKind; 5] = [
    FormKind::Ssh,
    FormKind::Ftp,
    FormKind::GoogleDrive,
    FormKind::WebDav,
    FormKind::S3,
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
    let (hosts, rows): (Vec<_>, Vec<_>) = rows(explorer, &home.query)
        .into_iter()
        .partition(|row| row.kind == ConnectRowKind::SshHost);
    home.selected = home.selected.min(rows.len().saturating_sub(1));
    move_selection(home, &keys, rows.len());
    ui.label(RichText::new(t("connect.new_connection")).color(theme::dim()));
    if let Some(pick) = type_picker(ui) {
        return pick;
    }
    if !hosts.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new(t("connect.group.ssh")).color(theme::dim()));
        if let Some(pick) = ssh_picker(ui, explorer, &hosts) {
            return pick;
        }
    }
    ui.add_space(8.0);
    ui.label(RichText::new(t("connect.open_server")).color(theme::dim()));
    search(ui, home);
    let clicked = list(ui, explorer, home, &rows);
    let pick = decide(explorer, home, &rows, &keys, clicked);
    if close_button(ui) {
        return Pick::Close;
    }
    pick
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

fn type_kinds() -> Vec<Option<FormKind>> {
    let mut kinds: Vec<Option<FormKind>> = TYPES.into_iter().map(Some).collect();
    if cfg!(windows) {
        kinds.push(None);
    }
    kinds
}

fn type_entry(kind: Option<FormKind>) -> Entry<'static> {
    match kind {
        Some(kind) => Entry {
            glyph: kinds::glyph(kind),
            title: kinds::title(kind),
            detail: kinds::subtitle(kind),
        },
        None => Entry {
            glyph: lucide::NETWORK,
            title: t("connect.kind.smb"),
            detail: t("connect.kind.smb_sub"),
        },
    }
}

fn type_picker(ui: &mut Ui) -> Option<Pick> {
    let kinds = type_kinds();
    let entries: Vec<Entry> = kinds.iter().copied().map(type_entry).collect();
    let index = select::dropdown(ui, t("connect.choose_type"), &entries)?;
    Some(picked_type(kinds[index]))
}

fn picked_type(kind: Option<FormKind>) -> Pick {
    kind.map_or(Pick::Network(None), |kind| {
        Pick::Form(Box::new(FormDraft::new(kind)))
    })
}

fn ssh_picker(ui: &mut Ui, explorer: &mut Explorer, hosts: &[ConnectRow]) -> Option<Pick> {
    let entries: Vec<Entry> = hosts
        .iter()
        .map(|host| Entry {
            glyph: lucide::TERMINAL,
            title: &host.title,
            detail: &host.detail,
        })
        .collect();
    let index = select::dropdown(ui, t("connect.choose_ssh"), &entries)?;
    Some(activate(explorer, &hosts[index], false))
}

fn search(ui: &mut Ui, home: &mut Home) {
    let edit = TextEdit::singleline(&mut home.query)
        .id(search_id())
        .hint_text(t("connect.search_hint"))
        .desired_width(f32::INFINITY);
    let response = ui.add(controls::search_field(ui, edit));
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
        .map_or(lucide::NETWORK, kinds::glyph);
    let entry = Entry {
        glyph,
        title: &title,
        detail: &row.detail,
    };
    select::paint_entry(ui, rect, &entry, selected);
    response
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

fn close_button(ui: &mut Ui) -> bool {
    let mut closed = false;
    button_row(ui, |ui| {
        closed = ui.add(Button::new(t("button.close"))).clicked()
    });
    closed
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
