//! The popup that edits a group, anchored at its chip. Changes apply as they are made.

use crate::action::Action;
use crate::theme;
use crate::views::icons::Icon;
use crate::views::icons::lucide;
use crate::views::menu;
use crate::views::modal::entered;
use crate::views::tab_drag::Slot;
use eframe::egui::containers::menu::menu_style;
use eframe::egui::{
    Align, Button, Context, Frame, Id, Layout, Margin, Popup, PopupCloseBehavior, Rect, Role,
    Sense, Stroke, TextEdit, Ui, WidgetInfo, vec2,
};
use fx_app::{Explorer, GroupColor, TabGroup, WindowId, t};

const SWATCH: f32 = 18.0;
const SWATCH_SPACING: f32 = 6.0;
const PADDING: i8 = 8;
/// Nine swatches in a row, with the padding around them.
const WIDTH: f32 = 9.0 * SWATCH + 8.0 * SWATCH_SPACING + 2.0 * PADDING as f32;

#[derive(Clone, Copy)]
struct State {
    group: u64,
    /// Shown right after the group was created: Cancel and Done instead of the group actions.
    creating: bool,
    /// Not shown yet, so the name field still has to take the focus.
    fresh: bool,
}

#[derive(Clone, Copy)]
enum Choice {
    Done,
    Cancel,
    NewTab,
    MoveToWindow,
    SaveAndClose,
    Ungroup,
    Delete,
}

fn state_id(window: WindowId) -> Id {
    Id::unique(("group-editor", window))
}

/// Opens the editor of `group` in window `window`.
pub fn open(ctx: &Context, window: WindowId, group: u64, creating: bool) {
    let state = State {
        group,
        creating,
        fresh: true,
    };
    ctx.data_mut(|d| d.insert_temp(state_id(window), state));
    ctx.request_repaint();
}

pub fn show(ui: &Ui, explorer: &mut Explorer, slots: &[Slot], actions: &mut Vec<Action>) {
    let id = state_id(explorer.window());
    let Some(state) = ui.data(|d| d.get_temp::<State>(id)) else {
        return;
    };
    let Some(group) = explorer.groups().iter().find(|g| g.id == state.group) else {
        ui.data_mut(|d| d.remove::<State>(id));
        return;
    };
    let chip = slots
        .iter()
        .find(|s| s.tab.is_none() && s.group.is_some_and(|g| g.id == state.group));
    let Some(chip) = chip else {
        // Created after the strip was drawn: the chip appears next frame.
        ui.ctx().request_repaint();
        return;
    };
    let group = group.clone();
    let (open, choice) = popup(ui, id, chip.rect, explorer, &group, state);
    if open && choice.is_none() {
        let seen = State {
            fresh: false,
            ..state
        };
        ui.data_mut(|d| d.insert_temp(id, seen));
        return;
    }
    ui.data_mut(|d| d.remove::<State>(id));
    // The popup is gone: redraw without it.
    ui.ctx().request_repaint();
    if let Some(choice) = choice {
        apply(explorer, group.id, choice, actions);
    }
}

/// Shows the popup; returns whether it stays open and what was chosen in it.
fn popup(
    ui: &Ui,
    id: Id,
    anchor: Rect,
    explorer: &mut Explorer,
    group: &TabGroup,
    state: State,
) -> (bool, Option<Choice>) {
    let mut open = true;
    // One popup per group, so the click that opens another group's editor does not close it again.
    let popup_id = id.with(("popup", group.id));
    let shown = Popup::new(popup_id, ui.ctx().clone(), anchor, ui.layer_id())
        .open_bool(&mut open)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .layout(Layout::top_down_justified(Align::Min))
        .style(menu_style)
        .gap(4.0)
        .show(|ui| {
            ui.set_width(WIDTH);
            let entered = name_field(ui, explorer, group, state.fresh);
            swatches(ui, explorer, group);
            let chosen = if state.creating {
                confirm_buttons(ui)
            } else {
                entries(ui)
            };
            chosen.or(entered.then_some(Choice::Done))
        });
    (open, shown.and_then(|r| r.inner))
}

fn padded() -> Frame {
    Frame::new().inner_margin(Margin::symmetric(PADDING, 4))
}

/// Returns true when Enter was pressed in the field.
fn name_field(ui: &mut Ui, explorer: &mut Explorer, group: &TabGroup, fresh: bool) -> bool {
    let mut name = group.name.clone();
    let response = padded()
        .show(ui, |ui| {
            let field = TextEdit::singleline(&mut name)
                .hint_text(t("tab_group.name_hint"))
                .desired_width(f32::INFINITY);
            ui.add(field)
        })
        .inner;
    if fresh {
        response.request_focus();
    }
    if response.changed() {
        explorer.rename_group(group.id, name);
    }
    entered(ui, &response)
}

pub(in crate::views) fn color_key(color: GroupColor) -> &'static str {
    match color {
        GroupColor::Blue => "group_color.blue",
        GroupColor::Purple => "group_color.purple",
        GroupColor::Cyan => "group_color.cyan",
        GroupColor::Orange => "group_color.orange",
        GroupColor::Yellow => "group_color.yellow",
        GroupColor::Pink => "group_color.pink",
        GroupColor::Green => "group_color.green",
        GroupColor::Gray => "group_color.gray",
        GroupColor::Red => "group_color.red",
    }
}

fn swatches(ui: &mut Ui, explorer: &mut Explorer, group: &TabGroup) {
    let picked = padded().show(ui, |ui| color_row(ui, group.color)).inner;
    if let Some(color) = picked {
        explorer.set_group_color(group.id, color);
    }
}

/// The nine colors in a row; returns the one clicked.
fn color_row(ui: &mut Ui, current: GroupColor) -> Option<GroupColor> {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SWATCH_SPACING;
        GroupColor::ALL.into_iter().fold(None, |picked, color| {
            let clicked = swatch(ui, color, color == current);
            clicked.then_some(color).or(picked)
        })
    })
    .inner
}

pub(in crate::views) fn swatch(ui: &mut Ui, color: GroupColor, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(SWATCH, SWATCH), Sense::click());
    let label = t(color_key(color));
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, label));
    let painter = ui.painter();
    painter.circle_filled(rect.center(), SWATCH / 2.0, theme::group_color(color));
    if selected {
        let ring = Stroke::new(2.0, theme::accent());
        painter.circle_stroke(rect.center(), SWATCH / 2.0 + 3.0, ring);
    }
    response.on_hover_text(label).clicked()
}

fn confirm_buttons(ui: &mut Ui) -> Option<Choice> {
    let mut choice = None;
    padded().show(ui, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let done = Button::new(t("tab_group.done")).stroke(Stroke::new(1.0, theme::accent()));
            if ui.add(done).clicked() {
                choice = Some(Choice::Done);
            }
            let cancel = Button::new(t("button.cancel")).fill(theme::panel_hi());
            if ui.add(cancel).clicked() {
                choice = Some(Choice::Cancel);
            }
        });
    });
    choice
}

fn entries(ui: &mut Ui) -> Option<Choice> {
    let mut choice = None;
    let mut entry = |ui: &mut Ui, icon: Icon, key: &'static str, value: Choice| {
        if menu::item(ui, icon, t(key), "", true) {
            choice = Some(value);
        }
    };
    ui.separator();
    entry(ui, lucide::NEW_TAB, "tab_group.new_tab", Choice::NewTab);
    // Without native multi-window support there is nowhere to move to.
    if !ui.ctx().embed_viewports() {
        entry(
            ui,
            Icon::APP_WINDOW,
            "tab_group.move_to_window",
            Choice::MoveToWindow,
        );
    }
    entry(
        ui,
        Icon::SAVE,
        "tab_group.save_and_close",
        Choice::SaveAndClose,
    );
    ui.separator();
    entry(ui, lucide::UNGROUP, "tab_group.ungroup", Choice::Ungroup);
    entry(ui, Icon::DISCARD, "tab_group.delete", Choice::Delete);
    choice
}

fn apply(explorer: &mut Explorer, group: u64, choice: Choice, actions: &mut Vec<Action>) {
    match choice {
        Choice::Done => {}
        Choice::Cancel => explorer.cancel_group(group),
        Choice::Ungroup => explorer.ungroup(group),
        Choice::NewTab => explorer.new_tab_in_group(group),
        Choice::MoveToWindow => actions.push(Action::MoveGroupToNewWindow(group)),
        Choice::SaveAndClose => explorer.save_and_close_group(group),
        Choice::Delete => explorer.delete_group(group),
    }
}
