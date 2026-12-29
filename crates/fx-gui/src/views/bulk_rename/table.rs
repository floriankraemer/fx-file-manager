//! The virtualised preview table: tick, current name, arrow, new name with the change highlighted, status.

use crate::theme;
use crate::views::icons::{self, lucide};
use eframe::egui::text::LayoutJob;
use eframe::egui::{Align, Color32, Label, Layout, Sense, TextFormat, TextStyle, Ui, vec2};
use egui_extras::{Column, TableBuilder, TableRow};
use egui_theme::widgets::toggle;
use fx_app::bulk_rename::{PlanItem, PreviewTab, Session, Status, changed_ranges};
use fx_app::t;
use std::borrow::Cow;
use std::ops::Range;
use std::path::MAIN_SEPARATOR;

const ROW_HEIGHT: f32 = 24.0;
const TICK_WIDTH: f32 = 40.0;
const ARROW_WIDTH: f32 = 24.0;
const STATUS_WIDTH: f32 = 150.0;
const NAME_MIN_WIDTH: f32 = 90.0;
const HIGHLIGHT_ALPHA: f32 = 0.25;

/// What the user did in the table this frame.
#[derive(Default)]
pub(super) struct Input {
    pub toggled: Option<usize>,
    pub focused: Option<usize>,
}

pub(super) fn show(
    ui: &mut Ui,
    session: &Session,
    tab: PreviewTab,
    focused: Option<usize>,
) -> Input {
    let mut input = Input::default();
    let count = session.row_count(tab);
    TableBuilder::new(ui)
        .id_salt("bulk-rename-rows")
        .striped(true)
        .sense(Sense::click())
        .auto_shrink([false, false])
        .cell_layout(Layout::left_to_right(Align::Center))
        .column(Column::exact(TICK_WIDTH))
        .column(Column::remainder().at_least(NAME_MIN_WIDTH).clip(true))
        .column(Column::exact(ARROW_WIDTH))
        .column(Column::remainder().at_least(NAME_MIN_WIDTH).clip(true))
        .column(
            Column::initial(STATUS_WIDTH)
                .at_least(60.0)
                .resizable(true)
                .clip(true),
        )
        .header(ROW_HEIGHT, header)
        .body(|body| {
            body.rows(ROW_HEIGHT, count, |mut row| {
                let index = session.row_at(tab, row.index());
                row.set_selected(focused == Some(index));
                cells(&mut row, session, index, &mut input);
                if row.response().clicked() {
                    input.focused = Some(index);
                }
            });
        });
    input
}

fn header(mut header: TableRow) {
    header.col(|_| {});
    for key in [
        "bulk_rename.ui.col_current",
        "",
        "bulk_rename.ui.col_new",
        "bulk_rename.ui.col_status",
    ] {
        header.col(|ui| {
            if !key.is_empty() {
                ui.label(
                    eframe::egui::RichText::new(t(key))
                        .strong()
                        .color(theme::header_text()),
                );
            }
        });
    }
}

fn cells(row: &mut TableRow, session: &Session, index: usize, input: &mut Input) {
    let item = &session.plan().items[index];
    let ink = ink(&item.status);
    row.col(|ui| {
        let mut ticked = item.status != Status::Skipped;
        let name = file_name(&item.from);
        if toggle(ui, &mut ticked, &name).changed() {
            input.toggled = Some(index);
        }
    });
    row.col(|ui| {
        ui.add(Label::new(current_name(ui, session, item)).truncate());
    });
    row.col(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
        icons::glyph(ui, rect, lucide::FORWARD, theme::dim());
    });
    row.col(|ui| {
        ui.add(Label::new(new_name(ui, item)).truncate());
    });
    row.col(|ui| status_cell(ui, item, ink));
}

fn ink(status: &Status) -> Color32 {
    match status {
        Status::Unchanged | Status::Skipped => theme::dim(),
        Status::Ok => theme::text(),
        _ => theme::error(),
    }
}

fn status_cell(ui: &mut Ui, item: &PlanItem, ink: Color32) {
    let text = item.status.to_string();
    let label = Label::new(eframe::egui::RichText::new(&text).color(ink)).truncate();
    ui.add(label).on_hover_text(text);
}

/// The folder part of a nested item, dimmed, then the name with the removed part marked.
fn current_name(ui: &Ui, session: &Session, item: &PlanItem) -> LayoutJob {
    let name = file_name(&item.from);
    let mut job = LayoutJob::default();
    if let Some(dir) = session
        .relative(&item.from)
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
    {
        let prefix = format!("{}{MAIN_SEPARATOR}", dir.display());
        job.append(&prefix, 0.0, format(ui, theme::dim(), None));
    }
    let span = item
        .status
        .is_changed()
        .then(|| changed_ranges(&name, &item.to_name).0);
    let base = if item.status.is_changed() {
        theme::text()
    } else {
        theme::dim()
    };
    append_marked(ui, &mut job, &name, span, base, theme::error());
    job
}

fn new_name(ui: &Ui, item: &PlanItem) -> LayoutJob {
    let mut job = LayoutJob::default();
    let name = file_name(&item.from);
    let span = item
        .status
        .is_changed()
        .then(|| changed_ranges(&name, &item.to_name).1);
    let base = ink(&item.status);
    let base = if base == theme::error() {
        theme::text()
    } else {
        base
    };
    append_marked(
        ui,
        &mut job,
        &item.to_name,
        span,
        base,
        theme::accent_text(),
    );
    job
}

fn append_marked(
    ui: &Ui,
    job: &mut LayoutJob,
    text: &str,
    span: Option<Range<usize>>,
    base: Color32,
    mark: Color32,
) {
    let Some(span) = span.filter(|s| !s.is_empty()) else {
        job.append(text, 0.0, format(ui, base, None));
        return;
    };
    job.append(&text[..span.start], 0.0, format(ui, base, None));
    job.append(&text[span.clone()], 0.0, format(ui, mark, Some(mark)));
    job.append(&text[span.end..], 0.0, format(ui, base, None));
}

fn format(ui: &Ui, color: Color32, background: Option<Color32>) -> TextFormat {
    TextFormat {
        font_id: TextStyle::Body.resolve(ui.style()),
        color,
        background: background.map_or(Color32::TRANSPARENT, |c| c.gamma_multiply(HIGHLIGHT_ALPHA)),
        ..TextFormat::default()
    }
}

fn file_name(path: &std::path::Path) -> Cow<'_, str> {
    path.file_name()
        .map_or(Cow::Borrowed(""), |n| n.to_string_lossy())
}
