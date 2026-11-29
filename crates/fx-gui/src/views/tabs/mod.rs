//! The tab strip: tabs shrink to fit, and scroll once they are at their narrowest.

mod layout;
mod overflow;
mod tab;
#[cfg(test)]
mod tests;

use super::menu::bar_button;
use super::tab_drag::{self, DraggedTab, Strip};
use crate::command::{Command, tip};
use eframe::egui::{
    self, Align, DragAndDrop, Frame, Id, Margin, PointerButton, Rect, Sense, Style, Ui, UiBuilder,
    pos2, vec2,
};
use fx_app::{Explorer, WindowId};
use overflow::{BUTTON, GAP};

/// The tabs' height plus the room below them.
const ROW_HEIGHT: f32 = 32.0;
const TAB_HEIGHT: f32 = 28.0;

/// The frame of the panel the strip sits in: no bottom margin, so the strip rests on the border.
pub fn frame(style: &Style) -> Frame {
    Frame::side_top_panel(style).inner_margin(Margin {
        left: 8,
        right: 8,
        top: 6,
        bottom: 0,
    })
}

/// What the user did to the strip; applied after it is drawn.
enum Intent {
    Activate(usize),
    Close(usize),
    NewTab,
}

pub fn show(ui: &mut Ui, explorer: &mut Explorer) {
    let mut intents = Vec::new();
    strip(ui, explorer, &mut intents);
    for intent in intents {
        apply(explorer, intent);
    }
}

fn apply(explorer: &mut Explorer, intent: Intent) {
    match intent {
        Intent::Activate(i) => explorer.set_active(i),
        Intent::Close(i) => explorer.close_tab(i),
        Intent::NewTab => explorer.new_tab(explorer.active().path().to_path_buf()),
    }
}

/// Where the parts of the strip go.
struct Plan {
    /// Width of every tab.
    widths: Vec<f32>,
    scrolls: bool,
    /// The area the tabs are shown in.
    view: Rect,
}

fn plan(ui: &Ui, explorer: &Explorer, row: Rect) -> Plan {
    let natural: Vec<f32> = explorer
        .tabs()
        .iter()
        .map(|t| tab::natural_width(ui, &t.title()))
        .collect();
    let taken = GAP * natural.len() as f32 + BUTTON;
    let fit = layout::fit(&natural, row.width() - taken);
    let view = if fit.scrolls {
        // An arrow on the left; an arrow and "+" on the right.
        let side = BUTTON + GAP;
        Rect::from_x_y_ranges(row.left() + side..=row.right() - 2.0 * side, row.y_range())
    } else {
        row
    };
    Plan {
        widths: fit.widths,
        scrolls: fit.scrolls,
        view,
    }
}

fn strip(ui: &mut Ui, explorer: &Explorer, intents: &mut Vec<Intent>) {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
    let plan = plan(ui, explorer, row);
    let window = explorer.window();
    let width = plan.widths.iter().map(|w| w + GAP).sum::<f32>();
    let content = if plan.scrolls { width } else { width + BUTTON };
    let mut tabs = Vec::new();
    let output = overflow::scroll_area(ui, plan.view, window, content, |ui, area| {
        tabs = show_tabs(ui, explorer, area, &plan.widths, intents);
        reveal_active(ui, window, explorer, &tabs, plan.view.width());
        if !plan.scrolls {
            new_tab_button(ui, area.right_top() - vec2(BUTTON, 0.0), intents);
        }
    });
    if plan.scrolls {
        let plus = overflow::button_rect(row, row.right());
        let right = overflow::button_rect(row, plus.left() - GAP);
        let left = overflow::button_rect(row, row.left() + BUTTON);
        overflow::arrows(ui, left, right, &output);
        new_tab_button(ui, plus.min, intents);
    }
    // The whole width of the panel takes a drop, not only the part the tabs cover.
    let rect = Rect::from_x_y_ranges(ui.max_rect().x_range(), row.y_range());
    let view = if plan.scrolls { plan.view } else { rect };
    let strip = Strip {
        rect,
        view,
        scrolls: plan.scrolls,
        tabs,
    };
    tab_drag::record_strip(ui.ctx(), strip);
}

/// Draws the tabs from the left of `area`; returns their rectangles.
fn show_tabs(
    ui: &mut Ui,
    explorer: &Explorer,
    area: Rect,
    widths: &[f32],
    intents: &mut Vec<Intent>,
) -> Vec<Rect> {
    let mut x = area.left();
    let mut rects = Vec::new();
    for (i, width) in widths.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(x, area.top()), vec2(*width, TAB_HEIGHT));
        show_tab(ui, explorer, i, rect, intents);
        rects.push(rect);
        x += width + GAP;
    }
    rects
}

fn show_tab(ui: &mut Ui, explorer: &Explorer, index: usize, rect: Rect, intents: &mut Vec<Intent>) {
    let current = &explorer.tabs()[index];
    let title = current.title();
    let truncated = rect.width() < tab::natural_width(ui, &title);
    let look = tab::Look {
        title: &title,
        selected: index == explorer.active_index(),
        full_path: truncated.then(|| current.path().display().to_string()),
    };
    let (response, close) = tab::show(ui, rect, current.id(), look);
    if response.drag_started_by(PointerButton::Primary) {
        let dragged = DraggedTab {
            tab: current.id(),
            from: explorer.window(),
        };
        DragAndDrop::set_payload(ui.ctx(), dragged);
    }
    if response.clicked() {
        intents.push(Intent::Activate(index));
    }
    if close || response.middle_clicked() {
        intents.push(Intent::Close(index));
    }
}

/// Scrolls the active tab into view when another tab becomes active or the strip changes width.
fn reveal_active(ui: &Ui, window: WindowId, explorer: &Explorer, tabs: &[Rect], width: f32) {
    let key = (explorer.active().id(), width as i32);
    let id = Id::unique(("tab-reveal", window));
    if ui.data(|d| d.get_temp::<(u64, i32)>(id)) == Some(key) {
        return;
    }
    ui.data_mut(|d| d.insert_temp(id, key));
    if let Some(rect) = tabs.get(explorer.active_index()) {
        ui.scroll_to_rect(*rect, None::<Align>);
    }
}

fn new_tab_button(ui: &mut Ui, at: egui::Pos2, intents: &mut Vec<Intent>) {
    let rect = Rect::from_min_size(at, vec2(BUTTON, TAB_HEIGHT));
    let mut child = ui.new_child(UiBuilder::new().id_salt("new-tab").max_rect(rect));
    let clicked = child
        .centered_and_justified(|ui| bar_button(ui, "+", true))
        .inner
        .on_hover_text(tip("tip.new_tab", Command::NewTab))
        .clicked();
    if clicked {
        intents.push(Intent::NewTab);
    }
}
