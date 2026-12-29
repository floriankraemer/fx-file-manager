//! The list of folder suggestions floating under the path field.

use super::icons::{self, Icon};
use crate::theme;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Area, Context, CursorIcon, Frame, Galley, Id, Label, Order, Rect, Response, RichText, Role,
    ScrollArea, Sense, TextFormat, TextStyle, Ui, WidgetInfo, pos2, vec2,
};
use egui_theme::widgets::MENU_ITEM_HEIGHT;
use fx_app::{PathSuggestions, SuggestionCaption, SuggestionRow, t, tr};
use std::path::PathBuf;
use std::sync::Arc;

const ROW_HEIGHT: f32 = MENU_ITEM_HEIGHT;
const PADDING: i8 = 4;
/// Radius of a hovered or highlighted row, as in menus.
const ROW_RADIUS: f32 = 4.0;
const INSET: f32 = 8.0;
const ICON: f32 = 16.0;
/// A parent path narrower than this would be nothing but an ellipsis.
const MIN_PARENT_WIDTH: f32 = 24.0;

#[derive(Default)]
pub(super) struct Dropdown {
    pub(super) clicked: Option<PathBuf>,
    pub(super) pointer_over: bool,
}

/// Shows `answer` under `field`, nothing without rows.
/// `highlight` is the highlighted row and whether to scroll it into view.
pub(super) fn show(
    ctx: &Context,
    id: Id,
    field: Rect,
    answer: &PathSuggestions,
    highlight: Option<(usize, bool)>,
) -> Dropdown {
    if answer.rows.is_empty() {
        return Dropdown::default();
    }
    let top = field.left_bottom() + vec2(0.0, 2.0);
    let area = Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(top)
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            let frame = Frame::popup(ui.style()).inner_margin(PADDING);
            let width = field.width() - frame.total_margin().sum().x;
            let height = ctx.content_rect().bottom() - top.y - 2.0 * ROW_HEIGHT;
            frame
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    caption(ui, &answer.caption);
                    rows(ui, answer, highlight, height.max(ROW_HEIGHT))
                })
                .inner
        });
    let pointer = ctx.input(|i| i.pointer.latest_pos());
    Dropdown {
        clicked: area.inner,
        pointer_over: pointer.is_some_and(|p| area.response.rect.contains(p)),
    }
}

fn caption(ui: &mut Ui, caption: &SuggestionCaption) {
    let text = match caption {
        SuggestionCaption::Recent => t("suggest.recent").to_owned(),
        SuggestionCaption::FolderIn(path) => tr(
            "suggest.folders_in",
            &[("path", &path.display().to_string())],
        ),
    };
    let text = RichText::new(text).small().color(theme::dim());
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        ui.add(Label::new(text).truncate().selectable(false));
    });
}

/// The rows, scrolling only in windows too short for them; returns the folder of the one clicked.
fn rows(
    ui: &mut Ui,
    answer: &PathSuggestions,
    highlight: Option<(usize, bool)>,
    max_height: f32,
) -> Option<PathBuf> {
    let recent = answer.caption == SuggestionCaption::Recent;
    let mut clicked = None;
    ScrollArea::vertical()
        .max_height(max_height)
        .min_scrolled_height(max_height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (index, suggestion) in answer.rows.iter().enumerate() {
                let reveal = highlight.filter(|(at, _)| *at == index);
                let response = row(ui, suggestion, recent, reveal.is_some());
                if reveal.is_some_and(|(_, scroll)| scroll) {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    clicked = Some(suggestion.path.clone());
                }
            }
        });
    clicked
}

fn row(ui: &mut Ui, row: &SuggestionRow, recent: bool, highlighted: bool) -> Response {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::ListBoxOption, true, row.path.display()));
    // Widget info only reports "toggled"; list options are announced as selected.
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_selected(highlighted));
    if highlighted {
        ui.painter().rect_filled(
            rect,
            ROW_RADIUS,
            egui_theme::theme::colors(ui.ctx()).selected_bg,
        );
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, ROW_RADIUS, theme::panel_hi());
    }
    let icon = Rect::from_center_size(
        pos2(rect.left() + INSET + ICON / 2.0, rect.center().y),
        vec2(ICON, ICON),
    );
    if recent {
        icons::glyph(ui, icon, Icon::HISTORY, theme::dim());
    } else {
        icons::paint_folder(ui, icon, &row.name, false);
    }
    let text = rect.with_min_x(icon.right() + INSET);
    label(ui, text.with_max_x(rect.right() - INSET), row);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// The dim parent path, then the name. The parent gives way first, so the name stays readable.
fn label(ui: &Ui, rect: Rect, row: &SuggestionRow) {
    let width = rect.width().max(0.0);
    let name = layout(ui, name_job(ui, row), width);
    let left = width - name.size().x;
    let parent = row.path.parent().filter(|_| left >= MIN_PARENT_WIDTH);
    let parent = parent.map(|path| {
        let mut job = LayoutJob::default();
        append(
            &mut job,
            ui,
            &path.join("").display().to_string(),
            theme::dim(),
        );
        layout(ui, job, left)
    });
    let mut x = rect.left();
    for galley in parent.into_iter().chain([name]) {
        let pos = pos2(x, rect.center().y - galley.size().y / 2.0);
        x += galley.size().x;
        ui.painter().galley(pos, galley, theme::text());
    }
}

/// The name with the part the typed text matched in the accent color.
fn name_job(ui: &Ui, row: &SuggestionRow) -> LayoutJob {
    let matched = row.matched.clone().unwrap_or(0..0);
    let mut job = LayoutJob::default();
    append(&mut job, ui, &row.name[..matched.start], theme::text());
    append(
        &mut job,
        ui,
        &row.name[matched.clone()],
        theme::accent_text(),
    );
    append(&mut job, ui, &row.name[matched.end..], theme::text());
    job
}

fn append(job: &mut LayoutJob, ui: &Ui, text: &str, color: eframe::egui::Color32) {
    let font = TextStyle::Body.resolve(ui.style());
    job.append(text, 0.0, TextFormat::simple(font, color));
}

fn layout(ui: &Ui, mut job: LayoutJob, width: f32) -> Arc<Galley> {
    job.wrap = TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}
