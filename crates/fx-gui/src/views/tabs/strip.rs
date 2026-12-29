//! Lays out and draws the chips, tabs and buttons, and records them as drop targets.

use super::intent::Intent;
use super::layout::{self, Item};
use super::overflow::{self, BUTTON, GAP};
use super::{chip, list, tab_menu};
use crate::command::{Command, tip};
use crate::theme;
use crate::views::icons::lucide;
use crate::views::server_look;
use crate::views::tab_drag::{self, Dragged, DraggedItem, Slot, Span, Strip};
use eframe::egui::scroll_area::ScrollAreaOutput;
use eframe::egui::{
    self, Align, DragAndDrop, Id, PointerButton, Rect, Response, Sense, Ui, UiBuilder, pos2, vec2,
};
use egui_theme::widgets::{Button, Kind, TAB_CURVE, TAB_HEIGHT, Tab};
use fx_app::{Explorer, TabGroup, t};

/// Room beside a group's chip; tabs touch each other.
const CHIP_MARGIN: f32 = 6.0;
/// The buttons stand this far below the top of the strip.
const BUTTON_TOP: f32 = 2.0;

/// The room an item keeps free on each of its sides.
fn margin(item: Item) -> f32 {
    match item {
        Item::Chip(_) => CHIP_MARGIN,
        Item::Tab(_) => 0.0,
    }
}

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
            let title = explorer.tab_title(current);
            tab_widget(explorer, current, &title).width(ui)
        }
    }
}

fn tab_widget<'a>(explorer: &Explorer, tab: &fx_app::Tab, title: &'a str) -> Tab<'a> {
    let dot = server_look::color(explorer.tab_color(tab));
    Tab::new(title, t("tip.close_tab")).dot(dot)
}

fn plan(ui: &Ui, explorer: &Explorer, row: Rect) -> Plan {
    let mut items: Vec<(Item, f32)> = layout::items(explorer)
        .into_iter()
        .map(|item| (item, natural_width(ui, explorer, item)))
        .collect();
    let is_tab = |item: &Item| matches!(item, Item::Tab(_));
    let chips: f32 = items
        .iter()
        .filter(|i| !is_tab(&i.0))
        .map(|i| i.1 + 2.0 * margin(i.0))
        .sum();
    let natural: Vec<f32> = items.iter().filter(|i| is_tab(&i.0)).map(|i| i.1).collect();
    let side = BUTTON + GAP;
    let saved = !explorer.saved_groups().is_empty();
    // "List all tabs" always shows once the strip scrolls, and before that only for saved groups.
    let list = if saved { side } else { 0.0 };
    let taken = chips + 2.0 * TAB_CURVE + BUTTON + list;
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
    let size = vec2(ui.available_width(), TAB_HEIGHT);
    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
    let plan = plan(ui, explorer, row);
    let window = explorer.window();
    let items = plan.items.iter();
    let width = items.map(|&(item, w)| w + 2.0 * margin(item)).sum::<f32>() + 2.0 * TAB_CURVE;
    let content = if plan.scrolls { width } else { width + BUTTON };
    let mut slots = Vec::new();
    let output = overflow::scroll_area(ui, plan.view, window, content, |ui, area| {
        slots = place(explorer, &plan.items, area);
        draw(ui, explorer, &slots, intents);
        lone_chip_lines(ui, explorer, area, &slots);
        reveal_active(ui, explorer, &slots, area, plan.view.width());
        if !plan.scrolls {
            new_tab_button(ui, area.right_top() + vec2(-BUTTON, BUTTON_TOP), intents);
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
        let at = overflow::button_rect(row.translate(vec2(0.0, BUTTON_TOP)), edge);
        list::button(ui, at, explorer, intents);
        edge -= BUTTON + GAP;
    }
    if !plan.scrolls {
        return;
    }
    let row = row.translate(vec2(0.0, BUTTON_TOP));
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
    let mut x = area.left() + TAB_CURVE;
    let mut slots = Vec::new();
    for &(item, width) in items {
        let left = x + margin(item);
        let rect = Rect::from_min_size(pos2(left, area.top()), vec2(width, TAB_HEIGHT));
        x = rect.right() + margin(item);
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
    let mut left = None;
    for (item, slot) in slots {
        match *item {
            Item::Chip(id) => show_chip(ui, explorer, id, slot.rect, intents),
            Item::Tab(index) => {
                let separator = left.is_some_and(|l| l != explorer.active_index());
                show_tab(ui, explorer, index, slot.rect, separator, intents);
            }
        }
        left = match *item {
            Item::Chip(_) => None,
            Item::Tab(index) => Some(index),
        };
    }
}

fn show_chip(ui: &mut Ui, explorer: &Explorer, id: u64, rect: Rect, intents: &mut Vec<Intent>) {
    let Some(group) = group(explorer, id) else {
        return;
    };
    // Centred on the unselected tabs, which are 2 points lower than their place.
    let response = chip::show(ui, rect.with_min_y(rect.top() + 2.0), group);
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

fn show_tab(
    ui: &mut Ui,
    explorer: &Explorer,
    index: usize,
    rect: Rect,
    separator: bool,
    intents: &mut Vec<Intent>,
) {
    let current = &explorer.tabs()[index];
    let title = explorer.tab_title(current);
    let close_hint = tip("tip.close_tab", Command::CloseTab);
    let line = current.group().and_then(|id| group(explorer, id));
    let shown = tab_widget(explorer, current, &title)
        .close_tooltip(&close_hint)
        .selected(index == explorer.active_index())
        .separator(separator)
        .group_line(line.map(|g| theme::group_color(g.color)))
        .show(ui, rect, current.id());
    let response = if shown.truncated {
        shown.response.on_hover_text(current.location().to_string())
    } else {
        shown.response
    };
    start_drag(ui, explorer, &response, Dragged::Tab(current.id()));
    if response.clicked() {
        intents.push(Intent::Activate(index));
    }
    if shown.closed || response.middle_clicked() {
        intents.push(Intent::Close(index));
    }
    response.context_menu(|ui| tab_menu::show(ui, explorer, index, intents));
}

/// Tabs carry their group's line themselves; a chip that stands alone gets a short one.
fn lone_chip_lines(ui: &Ui, explorer: &Explorer, row: Rect, slots: &[(Item, Slot)]) {
    for (item, slot) in slots {
        let Item::Chip(id) = *item else {
            continue;
        };
        let has_tabs = slots
            .iter()
            .any(|(item, s)| matches!(item, Item::Tab(_)) && s.group.is_some_and(|g| g.id == id));
        if let Some(group) = group(explorer, id).filter(|_| !has_tabs) {
            chip::underline(ui, row, slot.rect, group);
        }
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
    // With the curves of the selected tab, which reach beside it.
    ui.scroll_to_rect(slot.rect.expand2(vec2(TAB_CURVE, 0.0)), None::<Align>);
}

fn new_tab_button(ui: &mut Ui, at: egui::Pos2, intents: &mut Vec<Intent>) {
    let rect = Rect::from_min_size(at, vec2(BUTTON, BUTTON));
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
