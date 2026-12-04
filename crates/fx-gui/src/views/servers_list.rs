//! "Saved servers": the list to add, edit, remove and reorder them in. The order is the sidebar's.

use super::connect;
use super::modal::{button_row, modal_sized};
use crate::theme;
use eframe::egui::{
    Context, Key, Label, Modifiers, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke, Ui,
    UiBuilder, WidgetInfo, pos2, vec2,
};
use fx_app::{
    Explorer, ServerId, ServerProfile, color_from_name, format_time, profile_identity,
    provider_label, t,
};

const WIDTH: f32 = 640.0;
const ROW_HEIGHT: f32 = 28.0;
const LIST_HEIGHT: f32 = 260.0;
const DOT: f32 = 10.0;
const CELL_PAD: f32 = 8.0;
/// Share of the row for the name, type, address and last used columns.
const COLUMNS: [f32; 4] = [0.30, 0.14, 0.36, 0.20];

pub struct State {
    selected: Option<ServerId>,
    form: Option<connect::State>,
}

impl State {
    pub fn new() -> Self {
        Self {
            selected: None,
            form: None,
        }
    }
}

#[derive(Clone, Copy)]
enum Step {
    New,
    Edit,
    Remove,
    Close,
    Move(usize, usize),
}

/// Draws the list, or the form opened from it. Returns what the dialog host should do.
pub fn show(ctx: &Context, explorer: &mut Explorer, state: &mut State) -> connect::Outcome {
    if let Some(form) = &mut state.form {
        match connect::show(ctx, explorer, form) {
            connect::Outcome::Open => return connect::Outcome::Open,
            connect::Outcome::Close => state.form = None,
            network @ connect::Outcome::NetworkFolder(_) => return network,
        }
    }
    let mut step = None;
    let closed = modal_sized(ctx, "servers-list-dialog", WIDTH, |ui| {
        step = content(ui, explorer, state);
        matches!(step, Some(Step::Close))
    });
    if closed {
        return connect::Outcome::Close;
    }
    apply(explorer, state, step);
    connect::Outcome::Open
}

fn content(ui: &mut Ui, explorer: &mut Explorer, state: &mut State) -> Option<Step> {
    ui.heading(t("servers_list.title"));
    ui.add_space(8.0);
    keep_selection(explorer, state);
    let moved = keyboard(ui, explorer, state);
    let listed = list(ui, explorer, state);
    ui.add_space(4.0);
    ui.add(
        Label::new(
            RichText::new(t("servers_list.order_hint"))
                .small()
                .color(theme::dim()),
        )
        .wrap(),
    );
    let pressed = buttons(ui, state.selected.is_some());
    pressed.or(listed).or(moved)
}

/// The selection follows the server it was on, or falls back to the first one.
fn keep_selection(explorer: &Explorer, state: &mut State) {
    let known = state
        .selected
        .as_ref()
        .is_some_and(|id| explorer.server(id).is_some());
    if !known {
        state.selected = explorer.servers().first().map(|p| p.id.clone());
    }
}

fn position(explorer: &Explorer, id: &ServerId) -> Option<usize> {
    explorer.servers().iter().position(|p| p.id == *id)
}

/// Arrows select, Alt+arrows reorder, Enter edits; only while no button or field holds the focus.
fn keyboard(ui: &mut Ui, explorer: &Explorer, state: &mut State) -> Option<Step> {
    if ui.memory(|m| m.focused().is_some()) {
        return None;
    }
    let at = position(explorer, state.selected.as_ref()?)?;
    // Extra Alt is ignored when matching, so the Alt keys must be taken before the plain ones.
    let (alt_up, alt_down, up, down, enter) = ui.input_mut(|i| {
        (
            i.consume_key(Modifiers::ALT, Key::ArrowUp),
            i.consume_key(Modifiers::ALT, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::Enter),
        )
    });
    let last = explorer.servers().len() - 1;
    if alt_up && at > 0 {
        return Some(Step::Move(at, at - 1));
    }
    if alt_down && at < last {
        return Some(Step::Move(at, at + 1));
    }
    let target = if up {
        at.saturating_sub(1)
    } else if down {
        (at + 1).min(last)
    } else {
        at
    };
    state.selected = explorer.servers().get(target).map(|p| p.id.clone());
    enter.then_some(Step::Edit)
}

fn list(ui: &mut Ui, explorer: &Explorer, state: &mut State) -> Option<Step> {
    header(ui);
    if explorer.servers().is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new(t("servers_list.empty")).color(theme::dim()));
        return None;
    }
    let mut step = None;
    ScrollArea::vertical()
        .max_height(LIST_HEIGHT)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (index, profile) in explorer.servers().iter().enumerate() {
                step = row(ui, explorer, state, index, profile).or(step);
            }
        });
    step
}

fn column(rect: Rect, index: usize) -> Rect {
    let before: f32 = COLUMNS[..index].iter().sum();
    let left = rect.left() + rect.width() * before;
    let right = left + rect.width() * COLUMNS[index];
    Rect::from_min_max(
        pos2(left + CELL_PAD, rect.top()),
        pos2(right - CELL_PAD, rect.bottom()),
    )
}

fn header(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    let titles = [
        t("servers_list.name"),
        t("servers_list.type"),
        t("servers_list.address"),
        t("servers_list.last_used"),
    ];
    for (index, title) in titles.into_iter().enumerate() {
        cell(
            ui,
            column(rect, index),
            RichText::new(title).small().color(theme::dim()),
        );
    }
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, theme::border()),
    );
}

fn cell(ui: &mut Ui, rect: Rect, text: RichText) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.centered_and_justified(|ui| {
            ui.add(Label::new(text).truncate());
        });
    });
}

fn row(
    ui: &mut Ui,
    explorer: &Explorer,
    state: &mut State,
    index: usize,
    profile: &ServerProfile,
) -> Option<Step> {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), ROW_HEIGHT),
        Sense::click_and_drag(),
    );
    let selected = state.selected.as_ref() == Some(&profile.id);
    response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, selected, &profile.name));
    paint_row(ui, rect, &response, selected);
    paint_cells(ui, explorer, rect, profile, selected);
    if response.clicked() || response.drag_started() {
        state.selected = Some(profile.id.clone());
    }
    reorder(ui, &response, rect, index).or(response.double_clicked().then_some(Step::Edit))
}

fn paint_row(ui: &Ui, rect: Rect, response: &Response, selected: bool) {
    if selected {
        ui.painter().rect_filled(rect, 4, theme::selection_bg());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 4, theme::panel_hi());
    }
}

fn paint_cells(
    ui: &mut Ui,
    explorer: &Explorer,
    rect: Rect,
    profile: &ServerProfile,
    selected: bool,
) {
    let ink = if selected {
        theme::selection_text()
    } else {
        theme::text()
    };
    name_cell(ui, column(rect, 0), profile, ink);
    let last_used = explorer
        .server_last_used(&profile.id)
        .map_or_else(|| "—".to_owned(), format_time);
    let cells = [
        (1, provider_label(profile.kind()).to_owned()),
        (2, profile_identity(profile)),
        (3, last_used),
    ];
    for (index, text) in cells {
        cell(ui, column(rect, index), RichText::new(text).color(ink));
    }
}

fn name_cell(ui: &mut Ui, rect: Rect, profile: &ServerProfile, ink: eframe::egui::Color32) {
    let colour = profile.color.as_deref().and_then(color_from_name);
    let mut text = rect;
    if let Some(colour) = colour {
        let center = pos2(rect.left() + DOT / 2.0, rect.center().y);
        ui.painter()
            .circle_filled(center, DOT / 2.0, theme::group_color(colour));
    }
    text.min.x += DOT + 6.0;
    cell(ui, text, RichText::new(&profile.name).color(ink));
}

/// Dragging a row onto another moves it there. Returns the move, once the drag is released.
fn reorder(ui: &Ui, response: &Response, rect: Rect, index: usize) -> Option<Step> {
    response.dnd_set_drag_payload(index);
    if response.dnd_hover_payload::<usize>().is_some() {
        let line = Stroke::new(2.0, theme::accent());
        ui.painter().hline(rect.x_range(), rect.top(), line);
    }
    let from = response.dnd_release_payload::<usize>()?;
    Some(Step::Move(*from, index))
}

fn buttons(ui: &mut Ui, has_selection: bool) -> Option<Step> {
    let mut step = None;
    button_row(ui, |ui| {
        let close = ui.add(connect::primary(t("button.close")));
        let remove = ui.add_enabled(
            has_selection,
            eframe::egui::Button::new(t("servers_list.remove")),
        );
        let edit = ui.add_enabled(
            has_selection,
            eframe::egui::Button::new(t("servers_list.edit")),
        );
        let new = ui.button(t("servers_list.new"));
        step = [
            (close, Step::Close),
            (remove, Step::Remove),
            (edit, Step::Edit),
            (new, Step::New),
        ]
        .into_iter()
        .find_map(|(response, step)| response.clicked().then_some(step));
    });
    step
}

fn apply(explorer: &mut Explorer, state: &mut State, step: Option<Step>) {
    let Some(step) = step else {
        return;
    };
    match step {
        Step::New => state.form = Some(connect::State::new()),
        Step::Edit => edit_selected(explorer, state),
        Step::Remove => remove_selected(explorer, state),
        Step::Move(from, to) => explorer.move_server(from, to),
        Step::Close => {}
    }
}

fn edit_selected(explorer: &Explorer, state: &mut State) {
    let profile = state.selected.as_ref().and_then(|id| explorer.server(id));
    state.form = profile.map(connect::State::edit);
}

fn remove_selected(explorer: &mut Explorer, state: &mut State) {
    let Some(id) = state.selected.take() else {
        return;
    };
    let neighbour = position(explorer, &id).and_then(|at| {
        let servers = explorer.servers();
        servers
            .get(at + 1)
            .or_else(|| at.checked_sub(1).and_then(|before| servers.get(before)))
    });
    state.selected = neighbour.map(|p| p.id.clone());
    explorer.remove_saved_server(&id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use fx_app::{RemotePath, ServerBook, ServerConfig};

    struct Fixture {
        _dir: tempfile::TempDir,
        explorer: Explorer,
        state: State,
    }

    fn profile(id: &str) -> ServerProfile {
        ServerProfile {
            id: ServerId::new(id).unwrap(),
            name: id.to_owned(),
            color: None,
            icon: None,
            starting_folder: RemotePath::root(),
            config: ServerConfig::Ssh {
                host_or_alias: format!("{id}.example"),
                port: None,
            },
        }
    }

    fn fixture(ids: &[&str]) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let mut book = ServerBook::default();
        ids.iter().for_each(|id| book.upsert(profile(id)));
        book.save_to(&dir.path().join("servers.toml")).unwrap();
        let explorer = Explorer::with_state(
            None,
            dir.path().to_path_buf(),
            Default::default(),
            Default::default(),
            Some(dir.path().join("state.toml")),
            || {},
        );
        Fixture {
            _dir: dir,
            explorer,
            state: State::new(),
        }
    }

    fn order(fixture: &Fixture) -> Vec<String> {
        let servers = fixture.explorer.servers();
        servers.iter().map(|p| p.id.to_string()).collect()
    }

    fn run(fixture: Fixture, keys: &[(Modifiers, Key)]) -> Fixture {
        let mut harness = Harness::new_ui_state(
            |ui, f: &mut Fixture| {
                show(ui.ctx(), &mut f.explorer, &mut f.state);
            },
            fixture,
        );
        harness.step();
        for (modifiers, key) in keys {
            harness.key_press_modifiers(*modifiers, *key);
            harness.step();
        }
        harness.into_state()
    }

    #[test]
    fn alt_down_moves_the_selected_server_down_the_list() {
        let f = run(
            fixture(&["a", "b", "c"]),
            &[(Modifiers::ALT, Key::ArrowDown)],
        );
        assert_eq!(order(&f), ["b", "a", "c"]);
    }

    #[test]
    fn alt_up_moves_the_selection_up_after_arrows_selected_it() {
        let keys = [
            (Modifiers::NONE, Key::ArrowDown),
            (Modifiers::NONE, Key::ArrowDown),
            (Modifiers::ALT, Key::ArrowUp),
        ];
        let f = run(fixture(&["a", "b", "c"]), &keys);
        assert_eq!(order(&f), ["a", "c", "b"]);
    }

    #[test]
    fn alt_up_on_the_first_server_changes_nothing() {
        let f = run(fixture(&["a", "b"]), &[(Modifiers::ALT, Key::ArrowUp)]);
        assert_eq!(order(&f), ["a", "b"]);
    }

    #[test]
    fn plain_arrows_only_select() {
        let f = run(fixture(&["a", "b"]), &[(Modifiers::NONE, Key::ArrowDown)]);
        assert_eq!(order(&f), ["a", "b"]);
        assert_eq!(f.state.selected.map(|id| id.to_string()), Some("b".into()));
    }

    #[test]
    fn enter_opens_the_form_of_the_selected_server() {
        let f = run(fixture(&["a", "b"]), &[(Modifiers::NONE, Key::Enter)]);
        assert!(f.state.form.is_some());
    }
}
