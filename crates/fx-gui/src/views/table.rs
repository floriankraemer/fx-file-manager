use super::entries::{self, EntryContext, EntryInput};
use super::icons::{self, Icon};
use super::menu;
use crate::{action::Action, theme};
use eframe::egui::accesskit::SortDirection;
use eframe::egui::{Align, CursorIcon, Layout, RichText, Sense, Stroke, Ui, vec2};
use egui_extras::{Column, TableBuilder, TableRow};
use egui_theme::theme::CONTROL_HEIGHT;
use egui_theme::widgets;
use fx_app::{
    Density, DirView, Explorer, ListColumn, LoadState, Settings, SortColumn, SortSpec, ViewMode,
    age, cloud_status_label, extension, format_size, format_time, tr,
};
use fx_core::{CloudStatus, Entry, EntryKind};
use std::path::Path;
use std::time::SystemTime;

const SORT_ICON_WIDTH: f32 = 16.0;
const BUSY_SIZE: f32 = 20.0;
/// The design system's chip radius.
const CHIP_RADIUS: u8 = 4;

pub(super) fn row_height(density: Density) -> f32 {
    match density {
        Density::Compact => 20.0,
        Density::Comfortable => 28.0,
    }
}

/// Read-only state every row needs, snapshotted before the table borrows the UI.
struct RowContext<'a> {
    entries: EntryContext<'a>,
    columns: &'a [ListColumn],
    now: SystemTime,
}

/// What the user did in the table this frame; applied once rendering is done.
#[derive(Default)]
struct Interaction {
    entries: EntryInput,
    sort: Option<SortColumn>,
    /// The header being dragged this frame.
    column_drag: Option<ColumnDrag>,
    show_column: Option<(ListColumn, bool)>,
    /// A header dragged onto another column's slot.
    move_column: Option<(ListColumn, ListColumn)>,
    /// Widths of the columns the user finished resizing.
    column_widths: Option<Vec<(ListColumn, f32)>>,
}

/// A header drag in progress: positions in the header row, and the header's own rectangle.
struct ColumnDrag {
    from: usize,
    to: usize,
    header: egui::Rect,
}

/// Header cell extents of the previous frame. Drops resolve against them because later cells are not laid out yet.
#[derive(Clone, Default)]
struct HeaderLayout {
    columns: Vec<ListColumn>,
    spans: Vec<(f32, f32)>,
    /// A resize happened and has not been saved yet.
    resizing: bool,
}

impl HeaderLayout {
    fn width(&self, i: usize) -> f32 {
        self.spans[i].1 - self.spans[i].0
    }

    /// The layout after this frame, and the widths to save once a resize has settled.
    fn advance(
        &self,
        columns: &[ListColumn],
        spans: Vec<(f32, f32)>,
        pointer_down: bool,
    ) -> (Self, Option<Vec<(ListColumn, f32)>>) {
        let mut next = Self {
            columns: columns.to_vec(),
            spans,
            resizing: false,
        };
        // After a reorder or first frame there is nothing to compare, so no resize is assumed.
        if self.columns != next.columns || self.spans.len() != next.spans.len() {
            return (next, None);
        }
        let changed = (0..self.spans.len()).any(|i| (self.width(i) - next.width(i)).abs() > 0.5);
        next.resizing = self.resizing || changed;
        if !next.resizing || changed || pointer_down {
            return (next, None);
        }
        next.resizing = false;
        // The last column only fills what the others leave.
        let fixed = columns.len() - 1;
        let widths = (0..fixed).map(|i| (columns[i], next.width(i))).collect();
        (next, Some(widths))
    }
}

/// What the header cells of one frame read and report.
struct HeaderContext<'a> {
    sort: SortSpec,
    settings: &'a Settings,
    columns: &'a [ListColumn],
    last: &'a HeaderLayout,
}

pub fn show(
    ui: &mut Ui,
    explorer: &mut Explorer,
    scroll_to_selection: bool,
    actions: &mut Vec<Action>,
) {
    // Selectable labels grab clicks and drags, so rows would never see double/right clicks.
    ui.style_mut().interaction.selectable_labels = false;
    let can_paste = explorer.can_paste();
    let settings = explorer.settings();
    let tab = explorer.active();
    let Some(view) = loaded_view(ui, tab) else {
        return;
    };

    let columns = settings.visible_columns(view.listing.has_cloud);
    let sort = tab.sort();
    let scroll_row = tab.selected().filter(|_| scroll_to_selection);
    let order_len = tab.order().len();
    let list_font_size = settings.list_font_size;
    let density = settings.density;
    let modifiers = ui.input(|input| input.modifiers);
    let rows = RowContext {
        entries: EntryContext {
            explorer,
            view: &view,
            tab,
            folder: tab.folder_path(),
            single_click: settings.list_single_click,
            can_paste,
        },
        columns: &columns,
        now: SystemTime::now(),
    };
    let mut out = Interaction::default();
    let layout_key = ui.scope_id().with("header-layout");
    let last: HeaderLayout = ui.data(|d| d.get_temp(layout_key)).unwrap_or_default();
    let mut spans = Vec::new();
    let header = HeaderContext {
        sort,
        settings,
        columns: &columns,
        last: &last,
    };

    theme::dense_rows(ui);
    let scroll = table_builder(ui, settings, &columns, scroll_row)
        .header(CONTROL_HEIGHT, |row| {
            header_row(row, &header, &mut spans, &mut out)
        })
        .body(|body| {
            body.rows(
                theme::row_height(row_height(density), list_font_size),
                order_len,
                |mut row| entry_row(&mut row, &rows, &mut out.entries, actions),
            );
        });
    if let Some(drag) = &out.column_drag {
        paint_column_drag(ui, drag, &spans, &columns);
    }
    out.column_widths = store_header_layout(ui, layout_key, &last, &columns, spans);
    let empty = entries::below_content(&scroll);
    let menu = entries::BackgroundMenu {
        explorer,
        show_hidden: settings.show_hidden,
        can_paste,
        archive: explorer.active_archive().map(Path::to_path_buf),
    };
    entries::background(ui, empty, menu, actions);
    zoom_in(ui, scroll.inner_rect, actions);
    apply_columns(explorer, &out);
    entries::apply(ui, explorer, out.entries, modifiers);
    if let Some(column) = out.sort {
        explorer.active_mut().set_sort_column(column);
    }
}

/// Ctrl+wheel up over the list switches to the Icons view, mirroring the zoom out of it.
fn zoom_in(ui: &Ui, area: egui::Rect, actions: &mut Vec<Action>) {
    let zooming_in = ui.input(|i| i.zoom_delta()) > 1.0;
    if zooming_in && ui.rect_contains_pointer(area) {
        actions.push(Action::SetViewMode(ViewMode::Icons));
    }
}

/// The loaded listing; while loading or after a failure it draws that state and returns `None`.
pub(super) fn loaded_view(ui: &mut Ui, tab: &fx_app::Tab) -> Option<std::sync::Arc<DirView>> {
    match tab.state() {
        LoadState::Loading => {
            ui.centered_and_justified(|ui| {
                widgets::busy(ui, BUSY_SIZE);
            });
            None
        }
        LoadState::Failed(message) => {
            load_error(ui, tab.path(), message);
            None
        }
        LoadState::Loaded(view) => Some(view.clone()),
    }
}

/// Remembers this frame's header extents; returns the widths to save once a resize has settled.
fn store_header_layout(
    ui: &Ui,
    key: egui::Id,
    last: &HeaderLayout,
    columns: &[ListColumn],
    spans: Vec<(f32, f32)>,
) -> Option<Vec<(ListColumn, f32)>> {
    let pointer_down = ui.input(|i| i.pointer.any_down());
    let (layout, widths) = last.advance(columns, spans, pointer_down);
    ui.data_mut(|d| d.insert_temp(key, layout));
    widths
}

fn load_error(ui: &mut Ui, path: &Path, message: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(40.0);
        let (rect, _) = ui.allocate_exact_size(vec2(BUSY_SIZE, BUSY_SIZE), Sense::hover());
        icons::glyph(ui, rect, Icon::ERROR, theme::error());
        ui.colored_label(
            theme::error(),
            tr(
                "table.cannot_list",
                &[("path", &path.display().to_string())],
            ),
        );
        ui.colored_label(theme::error(), message);
    });
}

fn table_builder<'a>(
    ui: &'a mut Ui,
    settings: &Settings,
    columns: &[ListColumn],
    scroll_row: Option<usize>,
) -> TableBuilder<'a> {
    // Column widths are kept by position, so a new order must start from the saved widths again.
    let mut builder = TableBuilder::new(ui)
        .id_salt(("list-columns", columns))
        .striped(true)
        .resizable(true)
        .sense(Sense::click_and_drag())
        .cell_layout(Layout::left_to_right(Align::Center));
    for (i, column) in columns.iter().enumerate() {
        let spec = if i + 1 == columns.len() {
            Column::remainder()
        } else {
            Column::initial(settings.column_width(*column))
        };
        builder = builder.column(spec.at_least(column.min_width()).clip(true));
    }
    if let Some(row) = scroll_row {
        builder = builder.scroll_to_row(row, None);
    }
    builder
}

fn sort_column(column: ListColumn) -> Option<SortColumn> {
    match column {
        ListColumn::Name => Some(SortColumn::Name),
        ListColumn::Ext => Some(SortColumn::Ext),
        ListColumn::Size => Some(SortColumn::Size),
        ListColumn::Modified => Some(SortColumn::Modified),
        ListColumn::Created => Some(SortColumn::Created),
        ListColumn::Age | ListColumn::Status => None,
    }
}

/// The column headers; records each cell's extent in `spans`.
fn header_row(
    mut header: TableRow,
    ctx: &HeaderContext,
    spans: &mut Vec<(f32, f32)>,
    out: &mut Interaction,
) {
    for (i, column) in ctx.columns.iter().enumerate() {
        header.col(|ui| {
            let r = ui.max_rect();
            spans.push((r.left(), r.right()));
            header_cell(ui, i, *column, ctx, out);
        });
    }
}

fn sort_glyph(column: Option<SortColumn>, sort: SortSpec) -> Option<Icon> {
    if column != Some(sort.column) {
        return None;
    }
    Some(if sort.ascending {
        Icon::CHEVRON_UP
    } else {
        Icon::CHEVRON_DOWN
    })
}

/// The column name, followed by the sort direction on the sort column.
fn header_label(ui: &mut Ui, title: &str, direction: Option<Icon>) {
    let text = RichText::new(title).color(theme::header_text());
    let label = ui.add(egui::Label::new(text).selectable(false));
    let Some(direction) = direction else {
        return;
    };
    // The icon says nothing to a screen reader.
    let announced = match direction {
        Icon::CHEVRON_UP => SortDirection::Ascending,
        _ => SortDirection::Descending,
    };
    ui.ctx()
        .accesskit_node_builder(label.id, |node| node.set_sort_direction(announced));
    let (rect, _) = ui.allocate_exact_size(vec2(SORT_ICON_WIDTH, SORT_ICON_WIDTH), Sense::hover());
    icons::glyph(ui, rect, direction, theme::header_text());
}

/// One header cell: click sorts, dragging moves the column, right click lists the columns to show.
fn header_cell(
    ui: &mut Ui,
    index: usize,
    column: ListColumn,
    ctx: &HeaderContext,
    out: &mut Interaction,
) {
    let sort_by = sort_column(column);
    let r = ui.max_rect();
    ui.painter().hline(
        r.x_range(),
        r.bottom(),
        Stroke::new(1.0, egui_theme::theme::colors(ui.ctx()).separator),
    );
    // The whole cell is the click target, not just the label.
    let resp = ui.interact(r, ui.scope_id().with("sort"), Sense::click_and_drag());
    header_label(ui, column.header(), sort_glyph(sort_by, ctx.sort));
    if resp.clicked() {
        out.sort = sort_by;
    }
    resp.context_menu(|ui| column_menu(ui, ctx.settings, out));
    column_drag(ui, &resp, index, ctx, out);
}

/// Dragging a header onto another column's slot moves it there; a line marks the slot while dragging.
fn column_drag(
    ui: &Ui,
    resp: &egui::Response,
    index: usize,
    ctx: &HeaderContext,
    out: &mut Interaction,
) {
    if !resp.dragged() && !resp.drag_stopped() {
        return;
    }
    let Some(to) = ui
        .input(|i| i.pointer.interact_pos())
        .and_then(|p| nearest_span(&ctx.last.spans, p.x))
    else {
        return;
    };
    let columns = ctx.columns;
    if resp.drag_stopped() {
        out.move_column = (to != index && to < columns.len() && index < columns.len())
            .then(|| (columns[index], columns[to]));
        return;
    }
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    out.column_drag = Some(ColumnDrag {
        from: index,
        to,
        header: ui.max_rect(),
    });
}

/// Index of the span containing `x`, or the closest one.
fn nearest_span(spans: &[(f32, f32)], x: f32) -> Option<usize> {
    let gap = |(left, right): (f32, f32)| (left - x).max(x - right).max(0.0);
    (0..spans.len()).min_by(|a, b| gap(spans[*a]).total_cmp(&gap(spans[*b])))
}

/// Marks the drag over the whole table: the dragged column tinted, the target slot as a line, the name following the pointer.
fn paint_column_drag(ui: &Ui, drag: &ColumnDrag, spans: &[(f32, f32)], columns: &[ListColumn]) {
    let (Some(&(left, right)), Some(pointer)) =
        (spans.get(drag.from), ui.input(|i| i.pointer.interact_pos()))
    else {
        return;
    };
    let bottom = ui.max_rect().bottom();
    let y = drag.header.top()..=bottom;
    let accent = theme::accent();
    let painter = ui.painter();
    let source = egui::Rect::from_x_y_ranges(left..=right, y.clone());
    painter.rect_filled(source, 0.0, accent.gamma_multiply(0.14));
    let to = spans[drag.to.min(spans.len() - 1)];
    let edge = if drag.to > drag.from { to.1 } else { to.0 };
    painter.vline(edge, y, Stroke::new(3.0, accent));
    painter.circle_filled(egui::pos2(edge, drag.header.top() + 1.0), 4.0, accent);
    paint_drag_chip(ui, pointer, columns[drag.from].header());
}

/// A small label that follows the pointer so the dragged column stays identifiable.
fn paint_drag_chip(ui: &Ui, pointer: egui::Pos2, title: &str) {
    let layer = egui::LayerId::new(egui::Order::Tooltip, ui.scope_id().with("column-chip"));
    let painter = ui.ctx().layer_painter(layer);
    let galley = painter.layout_no_wrap(
        title.to_owned(),
        egui::TextStyle::Body.resolve(ui.style()),
        theme::on_accent(),
    );
    let rect = egui::Rect::from_min_size(pointer + egui::vec2(12.0, 10.0), galley.size())
        .expand2(egui::vec2(8.0, 3.0));
    painter.rect_filled(rect, f32::from(CHIP_RADIUS), theme::accent());
    painter.galley(rect.min + egui::vec2(8.0, 3.0), galley, theme::on_accent());
}

/// The header context menu: a check entry per column except Name, which cannot be hidden.
fn column_menu(ui: &mut Ui, settings: &Settings, out: &mut Interaction) {
    for column in ListColumn::ALL.into_iter().filter(|c| c.hideable()) {
        let shown = settings.column_shown(column);
        if menu::check(ui, column.label(), shown) {
            out.show_column = Some((column, !shown));
        }
    }
}

fn entry_row(
    row: &mut TableRow,
    ctx: &RowContext,
    out: &mut EntryInput,
    actions: &mut Vec<Action>,
) {
    let i = row.index();
    let e = &ctx.entries;
    let entry = &e.view.listing.entries[e.tab.order()[i] as usize];
    let name = e.view.listing.name(entry).to_string_lossy();
    row.set_selected(e.tab.is_selected(i));
    entry_cells(row, entry, &name, ctx);
    entries::respond(&row.response(), i, &name, entry.kind, e, out, actions);
}

fn entry_cells(row: &mut TableRow, entry: &Entry, name: &str, ctx: &RowContext) {
    let selected = ctx.entries.tab.is_selected(row.index());
    for column in ctx.columns {
        row.col(|ui| {
            // egui_extras would write selected rows in the accent colour.
            if selected {
                let text = egui_theme::theme::colors(ui.ctx()).selected_text;
                ui.visuals_mut().override_text_color = Some(text);
            }
            cell(ui, *column, entry, name, ctx.now);
        });
    }
}

fn cell(ui: &mut Ui, column: ListColumn, entry: &Entry, name: &str, now: SystemTime) {
    match column {
        ListColumn::Name => name_cell(ui, entry, name),
        ListColumn::Ext => ext_cell(ui, entry, name),
        ListColumn::Size => size_cell(ui, entry),
        ListColumn::Modified => time_cell(ui, entry.modified),
        ListColumn::Created => time_cell(ui, entry.created),
        ListColumn::Age => age_cell(ui, entry, now),
        ListColumn::Status => status_cell(ui, entry),
    }
}

fn name_cell(ui: &mut Ui, entry: &Entry, name: &str) {
    super::icons::entry(ui, entry.kind, name);
    ui.add(egui::Label::new(RichText::new(name).text_style(theme::list_style())).truncate());
}

fn ext_cell(ui: &mut Ui, entry: &Entry, name: &str) {
    if entry.kind == EntryKind::Dir {
        return;
    }
    ui.colored_label(
        theme::dim(),
        RichText::new(extension(name)).text_style(theme::list_style()),
    );
}

fn time_cell(ui: &mut Ui, time: Option<SystemTime>) {
    if let Some(time) = time {
        ui.colored_label(
            theme::dim(),
            RichText::new(format_time(time)).text_style(theme::list_style()),
        );
    }
}

/// Entries without a cloud state sit in a folder that has some, so they are plain local files.
fn status_cell(ui: &mut Ui, entry: &Entry) {
    if entry.kind == EntryKind::Dir {
        return;
    }
    let status = entry.cloud.unwrap_or(CloudStatus::Local);
    ui.colored_label(
        theme::dim(),
        RichText::new(cloud_status_label(status)).text_style(theme::list_style()),
    );
}

fn age_cell(ui: &mut Ui, entry: &Entry, now: SystemTime) {
    let (bucket, text) = age(entry.modified, now);
    if !text.is_empty() {
        age_badge(ui, &text, theme::age_color(bucket));
    }
}

fn size_cell(ui: &mut Ui, entry: &Entry) {
    if entry.kind == EntryKind::Dir {
        return;
    }
    let Some(size) = entry.size else {
        return;
    };
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(RichText::new(format_size(size)).text_style(theme::list_style()));
    });
}

/// Persists the column changes of this frame in one settings update.
fn apply_columns(explorer: &mut Explorer, out: &Interaction) {
    if out.show_column.is_none() && out.move_column.is_none() && out.column_widths.is_none() {
        return;
    }
    let mut settings = explorer.settings().clone();
    if let Some((column, shown)) = out.show_column {
        settings.set_column_shown(column, shown);
    }
    if let Some((column, target)) = out.move_column {
        settings.move_column(column, target);
    }
    for (column, width) in out.column_widths.iter().flatten() {
        settings.list_column_widths.insert(*column, *width);
    }
    explorer.set_settings(settings);
}

fn age_badge(ui: &mut Ui, text: &str, color: egui::Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.25))
        .stroke(egui::Stroke::new(1.0, color))
        .corner_radius(egui::CornerRadius::same(CHIP_RADIUS))
        .inner_margin(egui::Margin::symmetric(5, 0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(color));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::wait_for;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    #[test]
    fn only_the_sort_column_shows_a_direction() {
        let name = Some(SortColumn::Name);
        let ascending = SortSpec::default();
        let descending = SortSpec {
            ascending: false,
            ..ascending
        };
        assert!(matches!(
            sort_glyph(name, ascending),
            Some(Icon::CHEVRON_UP)
        ));
        assert!(matches!(
            sort_glyph(name, descending),
            Some(Icon::CHEVRON_DOWN)
        ));
        assert!(sort_glyph(Some(SortColumn::Size), ascending).is_none());
        assert!(sort_glyph(None, ascending).is_none());
    }

    #[test]
    fn zooming_in_over_the_list_switches_to_icons() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("alpha.txt"), b"").unwrap();
        let mut explorer =
            Explorer::with_settings(dir.path().to_path_buf(), Settings::default(), || {});
        wait_for(&mut explorer, |e| e.entry_path(0).is_some());
        let mut harness = Harness::builder()
            .with_size(eframe::egui::vec2(600.0, 300.0))
            .build_ui_state(
                |ui, (explorer, actions): &mut (Explorer, Vec<Action>)| {
                    crate::theme::apply(ui.ctx(), explorer.settings());
                    let style = ui.ctx().global_style();
                    ui.set_style(style);
                    show(ui, explorer, false, actions);
                },
                (explorer, Vec::new()),
            );
        harness.run();
        harness.hover_at(eframe::egui::pos2(300.0, 150.0));
        harness.step();
        harness.event(eframe::egui::Event::Zoom(1.2));
        harness.step();
        assert!(matches!(
            harness.state().1.as_slice(),
            [Action::SetViewMode(ViewMode::Icons)]
        ));
    }

    #[test]
    fn created_column_shows_the_birth_time_and_sorts_by_header_click() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("alpha.txt"), b"").unwrap();
        let settings = Settings {
            list_columns: vec![ListColumn::Name, ListColumn::Created],
            ..Settings::default()
        };
        let mut explorer = Explorer::with_settings(dir.path().to_path_buf(), settings, || {});
        wait_for(&mut explorer, |e| e.entry_path(0).is_some());
        let metadata = std::fs::metadata(dir.path().join("alpha.txt")).unwrap();
        let mut harness = Harness::builder()
            .with_size(eframe::egui::vec2(600.0, 300.0))
            .build_ui_state(
                |ui, explorer: &mut Explorer| {
                    // The list text style comes with the theme.
                    crate::theme::apply(ui.ctx(), explorer.settings());
                    let style = ui.ctx().global_style();
                    ui.set_style(style);
                    show(ui, explorer, false, &mut Vec::new());
                },
                explorer,
            );
        harness.run();
        if let Some(created) = fx_core::creation_time(&metadata) {
            harness.get_by_label(&format_time(created));
        }

        harness.get_by_label(ListColumn::Created.header()).click();
        harness.run();
        assert_eq!(harness.state().active().sort().column, SortColumn::Created);

        let header = harness.get_by_label(ListColumn::Created.header());
        assert_eq!(
            header.accesskit_node().sort_direction(),
            Some(SortDirection::Ascending)
        );
    }
}
