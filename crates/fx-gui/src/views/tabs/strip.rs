//! Lays out and draws the chips, tabs and buttons, and records them as drop targets.

use super::intent::Intent;
use super::layout::{self, Item};
use super::overflow::{self, BUTTON, GAP};
use super::{chip, list, tab, tab_menu};
use crate::command::{Command, tip};
use crate::views::icons::lucide;
use crate::views::server_look;
use crate::views::tab_drag::{self, Dragged, DraggedItem, Slot, Span, Strip};
use eframe::egui::scroll_area::ScrollAreaOutput;
use eframe::egui::{
    self, Align, DragAndDrop, Id, PointerButton, Rect, Response, Sense, Ui, UiBuilder, pos2, vec2,
};
use egui_theme::widgets::{Button, Kind};
use fx_app::{Explorer, TabGroup};

/// The tabs' height plus the room below them for the group lines.
const ROW_HEIGHT: f32 = 32.0;
const TAB_HEIGHT: f32 = 28.0;

/// Where the parts of the strip go.
struct Plan {
    items: Vec<(Item, f32)>,
    scrolls: bool,
    /// Whether the "List all tabs" button shows.
    lists: bool,
    /// The area the chips and tabs are shown in.
    view: Rect,
}

fn group(explorer: &Explorer, id: u64) -> Option<&TabGroup> {
    explorer.groups().iter().find(|g| g.id == id)
}

/// The width an item wants; a chip's never changes.
fn natural_width(ui: &Ui, explorer: &Explorer, item: Item) -> f32 {
    match item {
        Item::Chip(id) => group(explorer, id).map_or(0.0, |g| chip::width(ui, g)),
        Item::Tab(index) => {
            let current = &explorer.tabs()[index];
            let dot = tab_color(explorer, current).is_some();
            tab::natural_width(ui, &explorer.tab_title(current), dot)
        }
    }
}

fn plan(ui: &Ui, explorer: &Explorer, row: Rect) -> Plan {
    let mut items: Vec<(Item, f32)> = layout::items(explorer)
        .into_iter()
        .map(|item| (item, natural_width(ui, explorer, item)))
        .collect();
    let is_tab = |item: &Item| matches!(item, Item::Tab(_));
    let chips: f32 = items.iter().filter(|i| !is_tab(&i.0)).map(|i| i.1).sum();
    let natural: Vec<f32> = items.iter().filter(|i| is_tab(&i.0)).map(|i| i.1).collect();
    let side = BUTTON + GAP;
    let saved = !explorer.saved_groups().is_empty();
    // "List all tabs" always shows once the strip scrolls, and before that only for saved groups.
    let list = if saved { side } else { 0.0 };
    let taken = chips + GAP * items.len() as f32 + BUTTON + list;
    let fit = layout::fit(&natural, row.width() - taken);
    let tabs = items.iter_mut().filter(|i| is_tab(&i.0));
    for ((_, width), fitted) in tabs.zip(fit.widths) {
        *width = fitted;
    }
    let (left, right) = if fit.scrolls {
        // An arrow on the left; an arrow, "+" and "List all tabs" on the right.
        (side, 3.0 * side)
    } else {
        (0.0, list)
    };
    let view = Rect::from_x_y_ranges(row.left() + left..=row.right() - right, row.y_range());
    Plan {
        items,
        scrolls: fit.scrolls,
        lists: fit.scrolls || saved,
        view,
    }
}

/// Draws the strip; returns where the chips and tabs went.
pub fn show(ui: &mut Ui, explorer: &Explorer, intents: &mut Vec<Intent>) -> Vec<Slot> {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
    let plan = plan(ui, explorer, row);
    let window = explorer.window();
    let width: f32 = plan.items.iter().map(|(_, w)| w + GAP).sum();
    let content = if plan.scrolls { width } else { width + BUTTON };
    let mut slots = Vec::new();
    let output = overflow::scroll_area(ui, plan.view, window, content, |ui, area| {
        slots = place(explorer, &plan.items, area);
        draw(ui, explorer, &slots, intents);
        underlines(ui, explorer, area, &slots);
        reveal_active(ui, explorer, &slots, area, plan.view.width());
        if !plan.scrolls {
            new_tab_button(ui, area.right_top() - vec2(BUTTON, 0.0), intents);
        }
    });
    pinned_buttons(ui, explorer, row, &plan, &output, intents);
    let slots: Vec<Slot> = slots.into_iter().map(|(_, slot)| slot).collect();
    record(ui, explorer, row, &plan, slots.clone());
    slots
}

/// The buttons beside the scrolled part: arrows and "+" once it scrolls, and "List all tabs".
fn pinned_buttons(
    ui: &mut Ui,
    explorer: &Explorer,
    row: Rect,
    plan: &Plan,
    output: &ScrollAreaOutput<()>,
    intents: &mut Vec<Intent>,
) {
    let mut edge = row.right();
    if plan.lists {
        list::button(ui, overflow::button_rect(row, edge), explorer, intents);
        edge -= BUTTON + GAP;
    }
    if !plan.scrolls {
        return;
    }
    let plus = overflow::button_rect(row, edge);
    let right = overflow::button_rect(row, plus.left() - GAP);
    let left = overflow::button_rect(row, row.left() + BUTTON);
    overflow::arrows(ui, left, right, output);
    new_tab_button(ui, plus.min, intents);
}

fn record(ui: &Ui, explorer: &Explorer, row: Rect, plan: &Plan, slots: Vec<Slot>) {
    // Unless it scrolls, the whole width of the panel takes a drop, not only the part the tabs cover.
    let rect = Rect::from_x_y_ranges(ui.max_rect().x_range(), row.y_range());
    let strip = Strip {
        rect,
        view: if plan.scrolls { plan.view } else { rect },
        scrolls: plan.scrolls,
        slots,
        tabs: explorer.tabs().len(),
    };
    tab_drag::record_strip(ui.ctx(), strip);
}

fn span(explorer: &Explorer, id: u64) -> Option<Span> {
    let member = |t: &fx_app::Tab| t.group() == Some(id);
    Some(Span {
        id,
        first: explorer.tabs().iter().position(member)?,
        len: explorer.tabs().iter().filter(|t| member(t)).count(),
    })
}

/// Gives every item its place from the left of `area`.
fn place(explorer: &Explorer, items: &[(Item, f32)], area: Rect) -> Vec<(Item, Slot)> {
    let mut x = area.left();
    let mut slots = Vec::new();
    for &(item, width) in items {
        let rect = Rect::from_min_size(pos2(x, area.top()), vec2(width, TAB_HEIGHT));
        x += width + GAP;
        let (tab, group) = match item {
            Item::Chip(id) => (None, Some(id)),
            Item::Tab(index) => {
                let tab = &explorer.tabs()[index];
                (Some((index, tab.id())), tab.group())
            }
        };
        let group = group.and_then(|id| span(explorer, id));
        slots.push((item, Slot { rect, tab, group }));
    }
    slots
}

fn draw(ui: &mut Ui, explorer: &Explorer, slots: &[(Item, Slot)], intents: &mut Vec<Intent>) {
    for (item, slot) in slots {
        match *item {
            Item::Chip(id) => show_chip(ui, explorer, id, slot.rect, intents),
            Item::Tab(index) => show_tab(ui, explorer, index, slot.rect, intents),
        }
    }
}

fn show_chip(ui: &mut Ui, explorer: &Explorer, id: u64, rect: Rect, intents: &mut Vec<Intent>) {
    let Some(group) = group(explorer, id) else {
        return;
    };
    let response = chip::show(ui, rect, group);
    start_drag(ui, explorer, &response, Dragged::Group(id));
    if response.clicked() {
        intents.push(Intent::ToggleCollapsed(id));
    }
    if response.secondary_clicked() {
        intents.push(Intent::EditGroup(id));
    }
}

fn start_drag(ui: &Ui, explorer: &Explorer, response: &Response, item: Dragged) {
    if response.drag_started_by(PointerButton::Primary) {
        let from = explorer.window();
        DragAndDrop::set_payload(ui.ctx(), DraggedItem { item, from });
    }
}

fn tab_color(explorer: &Explorer, tab: &fx_app::Tab) -> Option<eframe::egui::Color32> {
    server_look::color(explorer.tab_color(tab))
}

fn show_tab(ui: &mut Ui, explorer: &Explorer, index: usize, rect: Rect, intents: &mut Vec<Intent>) {
    let current = &explorer.tabs()[index];
    let title = explorer.tab_title(current);
    let dot = tab_color(explorer, current);
    let truncated = rect.width() < tab::natural_width(ui, &title, dot.is_some());
    let look = tab::Look {
        title: &title,
        selected: index == explorer.active_index(),
        dot,
        full_path: truncated.then(|| current.location().to_string()),
    };
    let (response, close) = tab::show(ui, rect, current.id(), look);
    start_drag(ui, explorer, &response, Dragged::Tab(current.id()));
    if response.clicked() {
        intents.push(Intent::Activate(index));
    }
    if close || response.middle_clicked() {
        intents.push(Intent::Close(index));
    }
    response.context_menu(|ui| tab_menu::show(ui, explorer, index, intents));
}

fn underlines(ui: &Ui, explorer: &Explorer, row: Rect, slots: &[(Item, Slot)]) {
    for (item, slot) in slots {
        let Item::Chip(id) = *item else {
            continue;
        };
        let Some(group) = group(explorer, id) else {
            continue;
        };
        let member = |(_, s): &&(Item, Slot)| s.group.is_some_and(|g| g.id == id);
        let last = slots
            .iter()
            .rfind(member)
            .map_or(slot.rect, |(_, s)| s.rect);
        chip::underline(ui, row, slot.rect, last, group);
    }
}

/// Scrolls the active tab into view when another tab becomes active, it moves within the strip
/// or the strip changes width. Scrolling by the user changes none of these.
fn reveal_active(ui: &Ui, explorer: &Explorer, slots: &[(Item, Slot)], area: Rect, width: f32) {
    let active = Item::Tab(explorer.active_index());
    let Some((_, slot)) = slots.iter().find(|(item, _)| *item == active) else {
        return;
    };
    let place = slot.rect.x_range();
    let key = (
        explorer.active().id(),
        [place.min - area.left(), place.max - area.left(), width].map(|v| v.round() as i32),
    );
    let id = Id::unique(("tab-reveal", explorer.window()));
    if ui.data(|d| d.get_temp::<(u64, [i32; 3])>(id)) == Some(key) {
        return;
    }
    ui.data_mut(|d| d.insert_temp(id, key));
    ui.scroll_to_rect(slot.rect, None::<Align>);
}

fn new_tab_button(ui: &mut Ui, at: egui::Pos2, intents: &mut Vec<Intent>) {
    let rect = Rect::from_min_size(at, vec2(BUTTON, TAB_HEIGHT));
    let mut child = ui.new_child(UiBuilder::new().id_salt("new-tab").max_rect(rect));
    let clicked = child
        .centered_and_justified(|ui| {
            let hint = tip("tip.new_tab", Command::NewTab);
            let button = Button::new("+")
                .icon(lucide::PLUS)
                .text(None)
                .kind(Kind::Ghost)
                .hint(&hint);
            ui.add(button)
        })
        .inner
        .clicked();
    if clicked {
        intents.push(Intent::NewTab);
    }
}
