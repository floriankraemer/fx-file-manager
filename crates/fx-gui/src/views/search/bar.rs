use super::{SearchAction, State};
use crate::command::{Command, hint};
use crate::views::controls;
use crate::views::icons::{self, Icon};
use crate::{action::Action, theme};
use eframe::egui::{
    self, Align, Id, Key, Layout, Modifiers, Sense, Stroke, StrokeKind, TextEdit, TextStyle, Ui,
    text::{CCursor, CCursorRange},
    vec2,
};
use egui_theme::theme::CONTROL_HEIGHT;
use egui_theme::widgets::{Button, Kind, bar_frame, kbd};
use fx_app::{Explorer, SearchView, t, tr};
use std::path::Path;

const BAR_HEIGHT: f32 = CONTROL_HEIGHT;
const ICON_SLOT: f32 = 20.0;
const CHIP_HEIGHT: f32 = 20.0;
const CHIP_RADIUS: u8 = 4;
const LABEL_MAX_WIDTH: f32 = 220.0;
/// Below this width the label moves into the field's hint and the end button drops its text.
const NARROW: f32 = 520.0;

fn folder_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn field_id() -> Id {
    Id::unique("search-field")
}

fn raise(actions: &mut Vec<Action>, action: SearchAction) {
    actions.push(Action::Search(action));
}

/// The search panel under the toolbar; nothing while the window has no search bar.
pub fn bar(ui: &mut Ui, explorer: &Explorer, state: &mut State, actions: &mut Vec<Action>) {
    state.sync(explorer);
    if !state.open {
        return;
    }
    let panel = egui_theme::theme::colors(ui.ctx()).panel;
    egui::Panel::top("search")
        .frame(bar_frame(panel))
        .show(ui, |ui| row(ui, explorer, state, actions));
}

/// One 32 px row: icon, label, the field, then the fixed-size chips and buttons on the right.
fn row(ui: &mut Ui, explorer: &Explorer, state: &mut State, actions: &mut Vec<Action>) {
    let view = explorer.search();
    let narrow = ui.available_width() < NARROW;
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = BAR_HEIGHT;
        let (slot, _) = ui.allocate_exact_size(vec2(ICON_SLOT, BAR_HEIGHT), Sense::hover());
        icons::glyph(ui, slot, Icon::SEARCH, theme::dim());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            end_button(ui, view, narrow, actions);
            glob_chip(ui, view);
            case_toggle(
                ui,
                explorer.settings().search.case_sensitive,
                state,
                actions,
            );
            if view.is_some_and(SearchView::on_network) {
                kbd(ui, t("search.network")).on_hover_text(t("search.network_tip"));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let label = tr(
                    "search.label",
                    &[("folder", &folder_name(explorer.active().path()))],
                );
                field(ui, &label, narrow, state, explorer, actions);
            });
        });
    });
}

/// Stop while the walk runs (in the error colour on a network drive, where stopping matters most),
/// Clear once it ended.
fn end_button(ui: &mut Ui, view: Option<&SearchView>, narrow: bool, actions: &mut Vec<Action>) {
    let running = view.is_some_and(SearchView::is_running);
    let network = view.is_some_and(SearchView::on_network);
    let stop = if network { Kind::Danger } else { Kind::Ghost };
    let (glyph, key, action, kind) = if running {
        (Icon::STOP_CIRCLE, "search.stop", SearchAction::Stop, stop)
    } else {
        (
            Icon::CANCEL,
            "search.clear",
            SearchAction::Close,
            Kind::Ghost,
        )
    };
    let label = format!("{} · {}", t(key), hint(Command::CloseSearch));
    let shown = (!narrow).then_some(label.as_str());
    let button = Button::new(&label)
        .icon(glyph)
        .text(shown)
        .kind(kind)
        .hint(&label);
    if ui.add(button).clicked() {
        raise(actions, action);
    }
}

/// Lit while the search runs as a glob; unlit before any search exists.
fn glob_chip(ui: &mut Ui, view: Option<&SearchView>) {
    let lit = view.is_some_and(SearchView::is_glob);
    let text = t("search.glob_chip");
    let response = if lit {
        lit_chip(ui, text)
    } else {
        kbd(ui, text)
    };
    response.on_hover_text(t("search.glob_tip"));
}

/// A key chip in the selected look.
fn lit_chip(ui: &mut Ui, text: &str) -> egui::Response {
    let colors = egui_theme::theme::colors(ui.ctx());
    let font = TextStyle::Small.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, colors.selected_text);
    let size = vec2(galley.size().x + 12.0, CHIP_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        CHIP_RADIUS,
        colors.selected_bg,
        Stroke::new(1.0, colors.accent),
        StrokeKind::Inside,
    );
    let at = rect.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, colors.selected_text);
    response
}

/// The `Aa` button: selected while searches match case.
fn case_toggle(ui: &mut Ui, on: bool, state: &mut State, actions: &mut Vec<Action>) {
    let label = t("search.case_tip");
    let button = Button::new(label)
        .text(Some(t("search.case_chip")))
        .kind(Kind::Ghost)
        .selected(on)
        .hint(label);
    if ui.add(button).clicked() {
        raise(actions, SearchAction::ToggleCase);
        state.refocus = true;
        ui.ctx().request_repaint();
    }
}

/// The query field. Every change restarts the search; arrows move the result selection while it has focus.
/// Wide bars show `label` before it, narrow ones use it as the hint.
fn field(
    ui: &mut Ui,
    label: &str,
    narrow: bool,
    state: &mut State,
    explorer: &Explorer,
    actions: &mut Vec<Action>,
) {
    let label_id = (!narrow).then(|| bar_label(ui, label).id);
    let id = field_id();
    let hint_text = if narrow { label } else { "" };
    let edit = TextEdit::singleline(&mut state.text)
        .id(id)
        .hint_text(hint_text)
        .desired_width(ui.available_width());
    let mut out = controls::field(edit).show(ui);
    if std::mem::take(&mut state.refocus) {
        out.response.request_focus();
    }
    if let Some(id) = label_id {
        out.response.response.clone().labelled_by(id);
    }
    if std::mem::take(&mut state.focus) {
        out.response.request_focus();
        let end = CCursor::new(state.text.chars().count());
        out.state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(0), end)));
        out.state.store(ui.ctx(), id);
    }
    if out.response.changed() {
        raise(actions, SearchAction::Start(state.text.clone()));
    }
    if out.response.has_focus() {
        arrows(ui, actions);
    }
    if out.response.lost_focus() {
        leave_field(ui, explorer, actions);
    }
}

fn bar_label(ui: &mut Ui, label: &str) -> egui::Response {
    let font = TextStyle::Body.resolve(ui.style());
    let natural = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme::dim());
    let width = natural.size().x.min(LABEL_MAX_WIDTH);
    let text = egui::RichText::new(label).color(theme::dim());
    ui.add_sized([width, BAR_HEIGHT], egui::Label::new(text).truncate())
}

fn arrows(ui: &Ui, actions: &mut Vec<Action>) {
    for (key, delta) in [(Key::ArrowDown, 1), (Key::ArrowUp, -1)] {
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
            raise(actions, SearchAction::MoveSelection(delta));
        }
    }
}

/// Enter opens the selected result (the first when none is selected); Esc stops or closes.
fn leave_field(ui: &Ui, explorer: &Explorer, actions: &mut Vec<Action>) {
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        raise(actions, SearchAction::Escape);
    } else if ui.input(|i| i.key_pressed(Key::Enter))
        && let Some(search) = explorer.search().filter(|s| s.matches() > 0)
    {
        raise(
            actions,
            SearchAction::OpenHit(search.selected().unwrap_or(0)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    type Fixture = (Explorer, State, Vec<Action>);

    fn harness(explorer: Explorer) -> Harness<'static, Fixture> {
        let mut state = State::default();
        state.open();
        Harness::new_ui_state(
            |ui, (explorer, state, actions): &mut Fixture| bar(ui, explorer, state, actions),
            (explorer, state, Vec::new()),
        )
    }

    fn raised(harness: &Harness<'_, Fixture>) -> Vec<SearchAction> {
        harness
            .state()
            .2
            .iter()
            .filter_map(|a| match a {
                Action::Search(a) => Some(a.clone()),
                _ => None,
            })
            .collect()
    }

    fn field_focused(harness: &Harness<'_, Fixture>) -> bool {
        harness.ctx.memory(|m| m.has_focus(field_id()))
    }

    #[test]
    fn the_case_toggle_raises_an_action_and_the_field_keeps_focus() {
        let mut harness = harness(crate::test_support::searching_explorer());
        harness.run();
        assert!(field_focused(&harness));
        harness.get_by_label(t("search.case_tip")).click();
        harness.run();
        assert_eq!(raised(&harness), [SearchAction::ToggleCase]);
        assert!(field_focused(&harness));
    }

    #[test]
    fn enter_in_the_field_opens_the_first_result() {
        let mut harness = harness(crate::test_support::searching_explorer());
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();
        assert!(raised(&harness).contains(&SearchAction::OpenHit(0)));
    }

    #[test]
    fn escape_in_the_field_raises_escape() {
        let mut harness = harness(crate::test_support::searching_explorer());
        harness.run();
        harness.key_press(Key::Escape);
        harness.run();
        assert_eq!(raised(&harness), [SearchAction::Escape]);
    }

    #[test]
    fn arrow_keys_in_the_field_move_the_selection() {
        for (key, delta) in [(Key::ArrowDown, 1), (Key::ArrowUp, -1)] {
            let mut harness = harness(crate::test_support::searching_explorer());
            harness.run();
            harness.key_press(key);
            harness.run();
            assert_eq!(raised(&harness), [SearchAction::MoveSelection(delta)]);
        }
    }
}
