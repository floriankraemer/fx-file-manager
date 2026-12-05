//! The bulk rename dialog: a resizable window over a dimmed backdrop. All state and logic live in
//! `fx_app::bulk_rename::Session`; this module renders it and forwards input.

mod chain;
mod detail;
mod fields;
mod footer;
mod header;
mod scope;
mod table;
mod token;
mod widgets;

use super::CONTENT_PADDING;
use eframe::egui::{
    Align, Color32, Context, Frame, Id, Key, Layout, Modifiers, Order, Popup, Sense, Ui, Vec2,
    Window, vec2,
};
use fx_app::Explorer;
use fx_app::bulk_rename::{PreviewTab, Session};
use header::Prompt;
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_SIZE: [f32; 2] = [980.0, 620.0];
const MIN_SIZE: Vec2 = vec2(760.0, 520.0);
const DEFAULT_PANEL_WIDTH: f32 = 340.0;
const MIN_PANEL_WIDTH: f32 = 260.0;
const MIN_PREVIEW_WIDTH: f32 = 360.0;
const DIVIDER_WIDTH: f32 = 10.0;
const SCREEN_MARGIN: f32 = 24.0;
const BACKDROP_ALPHA: u8 = 120;
const PROGRESS_REPAINT: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Open,
    Cancel,
    Submit,
}

pub struct State {
    session: Session,
    tab: PreviewTab,
    /// The focused plan row and the item list generation it belongs to.
    focused: Option<(u64, usize)>,
    panel_width: f32,
    size: Vec2,
    prompt: Option<Prompt>,
}

impl State {
    /// None inside an archive or without a selection.
    pub fn open(ctx: &Context, explorer: &Explorer) -> Option<Self> {
        let ctx = ctx.clone();
        let session = Session::open(explorer, Arc::new(move || ctx.request_repaint()))?;
        let saved = &explorer.settings().bulk_rename;
        Some(Self {
            session,
            tab: PreviewTab::All,
            focused: None,
            panel_width: saved.panel_width.unwrap_or(DEFAULT_PANEL_WIDTH),
            size: saved.window.unwrap_or(DEFAULT_SIZE).into(),
            prompt: None,
        })
    }

    fn focused_row(&self) -> Option<usize> {
        let (generation, row) = self.focused?;
        (generation == self.session.generation()).then_some(row)
    }

    fn persist(&self, explorer: &mut Explorer, submitted: bool) {
        let mut settings = explorer.settings().clone();
        if submitted {
            self.session.store(&mut settings.bulk_rename);
        }
        settings.bulk_rename.window = Some(self.size.into());
        settings.bulk_rename.panel_width = Some(self.panel_width);
        if settings != *explorer.settings() {
            explorer.set_settings(settings);
        }
    }
}

/// Draws the dialog. Returns true when it should be closed.
pub fn show(ctx: &Context, state: &mut State, explorer: &mut Explorer) -> bool {
    state.session.poll();
    if state.session.walking().is_some() || state.session.reading().is_some() {
        ctx.request_repaint_after(PROGRESS_REPAINT);
    }
    backdrop(ctx);
    let drawn = window(ctx, state)
        .show(ctx, |ui| content(ui, state, explorer))
        .and_then(|response| response.inner);
    let outcome = match drawn {
        Some(Outcome::Open) | None => keys(ctx, state),
        Some(decided) => decided,
    };
    finish(explorer, state, outcome)
}

fn finish(explorer: &mut Explorer, state: &State, outcome: Outcome) -> bool {
    match outcome {
        Outcome::Open => return false,
        Outcome::Submit => explorer.bulk_rename(state.session.renames()),
        Outcome::Cancel => {}
    }
    state.persist(explorer, outcome == Outcome::Submit);
    true
}

fn keys(ctx: &Context, state: &mut State) -> Outcome {
    let submit =
        state.session.ready() && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
    if submit {
        return Outcome::Submit;
    }
    let escape = ctx.input(|i| i.key_pressed(Key::Escape));
    if !escape || Popup::is_any_open(ctx) {
        return Outcome::Open;
    }
    if state.prompt.take().is_some() {
        return Outcome::Open;
    }
    Outcome::Cancel
}

fn backdrop(ctx: &Context) {
    let rect = ctx.content_rect();
    eframe::egui::Area::new(Id::unique("bulk-rename-backdrop"))
        .order(Order::Middle)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::click_and_drag());
            let dim = Color32::from_black_alpha(BACKDROP_ALPHA);
            ui.painter().rect_filled(rect, 0.0, dim);
        });
}

fn window(ctx: &Context, state: &State) -> Window<'static> {
    let screen = ctx.content_rect();
    let max = screen.size() - Vec2::splat(SCREEN_MARGIN);
    let size = state.size.max(MIN_SIZE).min(max);
    let frame = Frame::window(&ctx.global_style()).inner_margin(CONTENT_PADDING);
    Window::new("")
        .id(Id::unique("bulk-rename-window"))
        .title_bar(false)
        .order(Order::Foreground)
        .frame(frame)
        .resizable(true)
        .collapsible(false)
        .min_size(MIN_SIZE.min(max))
        .max_size(max)
        .default_size(size)
        .default_pos(screen.center() - size / 2.0)
}

fn content(ui: &mut Ui, state: &mut State, explorer: &mut Explorer) -> Outcome {
    state.size = ui.available_size();
    let mut outcome = Outcome::Open;
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        outcome = footer::show(ui, &mut state.session);
        ui.separator();
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            if header::show(ui, &mut state.session, &mut state.prompt, explorer) {
                outcome = Outcome::Cancel;
            }
            ui.separator();
            body(ui, state);
        });
    });
    outcome
}

fn body(ui: &mut Ui, state: &mut State) {
    let size = ui.available_size();
    let widest = (size.x - MIN_PREVIEW_WIDTH - DIVIDER_WIDTH).max(MIN_PANEL_WIDTH);
    state.panel_width = state.panel_width.clamp(MIN_PANEL_WIDTH, widest);
    let spacing = ui.spacing().item_spacing;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let rules = vec2(state.panel_width, size.y);
        ui.allocate_ui_with_layout(rules, Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing = spacing;
            chain::show(ui, &mut state.session);
        });
        divider(ui, size.y, &mut state.panel_width);
        let preview = vec2(ui.available_width(), size.y);
        ui.allocate_ui_with_layout(preview, Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing = spacing;
            preview_column(ui, state);
        });
    });
}

fn divider(ui: &mut Ui, height: f32, width: &mut f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(DIVIDER_WIDTH, height), Sense::drag());
    if response.dragged() {
        *width += response.drag_delta().x;
    }
    let hot = response.hovered() || response.dragged();
    if hot {
        ui.ctx()
            .set_cursor_icon(eframe::egui::CursorIcon::ResizeHorizontal);
    }
    let color = if hot {
        crate::theme::accent()
    } else {
        crate::theme::border()
    };
    ui.painter()
        .line_segment([rect.center_top(), rect.center_bottom()], (1.0, color));
}

fn preview_column(ui: &mut Ui, state: &mut State) {
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        let focused = state.focused_row();
        detail::show(ui, &state.session, focused);
        ui.add_space(4.0);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            scope::bar(ui, &mut state.session);
            scope::tabs(ui, &mut state.tab, &state.session);
            let input = table::show(ui, &state.session, state.tab, focused);
            apply(state, input);
        });
    });
}

fn apply(state: &mut State, input: table::Input) {
    if let Some(row) = input.focused {
        state.focused = Some((state.session.generation(), row));
    }
    if let Some(row) = input.toggled {
        state.session.toggle_skip(row);
    }
}
