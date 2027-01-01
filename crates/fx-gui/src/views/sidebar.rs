use super::custom_menu;
use super::free_space;
use super::icons::{self, Icon, lucide};
use super::server_sidebar::{self, Event};
use super::{dnd, menu, row};
use crate::command::{Command, hint};
use crate::theme;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    CursorIcon, Label, Painter, Rect, Response, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2,
};
use fx_app::{Children, Explorer, Place, PlaceGroup, SpaceInfo, TreeNode, bookmark_places, t, tr};
use fx_core::{Device, DeviceAction, Location};
use std::path::{Path, PathBuf};

const INDENT: f32 = 16.0;
const CHEVRON_W: f32 = 12.0;
/// Size of the arrow that ends each step of the path trail.
const STEP_SIZE: f32 = 16.0;
/// Room the eject button takes at the right edge of a device row.
const EJECT_SLOT: f32 = 24.0;
const EJECT_SIZE: f32 = 16.0;

enum Action {
    Navigate(PathBuf),
    Toggle(PathBuf),
    OpenInNewTab(PathBuf),
    PasteInto(PathBuf),
    Copy(PathBuf, bool),
    CompressZip(PathBuf),
    CopyPath(PathBuf),
    Delete(PathBuf),
    Drop(Vec<PathBuf>, PathBuf),
    NotFound(PathBuf),
    AddBookmark(PathBuf),
    RemoveBookmark(usize),
    /// Move the first group to the slot of the second.
    MoveGroup(PlaceGroup, PlaceGroup),
    /// Move the bookmark at the first index to the second.
    MoveBookmark(usize, usize),
    /// Eject, unmount, disconnect or reconnect a device.
    RunDevice(Device, DeviceAction),
    OpenServer(Event),
}

/// Which bookmark a row shows and whether its folder can be used.
#[derive(Clone, Copy)]
struct BookmarkRow {
    index: usize,
    available: bool,
}

pub fn show(
    ui: &mut Ui,
    explorer: &mut Explorer,
    places: &[Place],
    actions: &mut Vec<crate::action::Action>,
) {
    let (path, scroll) = reveal_active(ui, explorer, places);
    let mut action = None;
    // A reserved (non-floating) bar keeps the row highlight from running under it.
    ui.spacing_mut().scroll.floating = false;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut walk = TreeWalk {
                explorer,
                current: &path,
                scroll,
                last_bookmark_rows: Vec::new(),
                bookmark_rows: Vec::new(),
                action: &mut action,
                actions,
            };
            place_groups(ui, places, &mut walk);
        });
    if let Some(action) = action {
        apply(ui, explorer, action, actions);
    }
}

/// The top-level tree nodes in the order the sidebar shows them.
pub fn roots(explorer: &Explorer, places: &[Place]) -> Vec<TreeNode> {
    let bookmarks = bookmark_places(explorer.bookmarks());
    let show_share = explorer.settings().show_share_names;
    let mut roots = Vec::new();
    for group in explorer.settings().sidebar_groups() {
        let pool = if group == PlaceGroup::Bookmarks {
            &bookmarks[..]
        } else {
            places
        };
        roots.extend(pool.iter().filter(|p| p.group == group).map(|p| TreeNode {
            name: p.title(show_share),
            path: p.path.clone(),
        }));
    }
    roots
}

/// Reveals the active path whenever it changes and scrolls to it on the following frame.
/// Returns the active path and whether to scroll to it this frame.
fn reveal_active(ui: &Ui, explorer: &mut Explorer, places: &[Place]) -> (PathBuf, bool) {
    let key = ui.scope_id().with("revealed");
    let path = explorer.active().path().to_path_buf();
    let last: Option<PathBuf> = ui.data(|d| d.get_temp(key));
    let scroll =
        last.as_ref() == Some(&path) && ui.data(|d| d.get_temp(key.with("scroll")) == Some(true));
    if last.as_ref() == Some(&path) {
        if scroll {
            ui.data_mut(|d| d.insert_temp(key.with("scroll"), false));
        }
        return (path, scroll);
    }
    // The places arrive from the background, so the first frames may have no root to reveal the path under.
    if places.is_empty() {
        return (path, false);
    }
    let roots: Vec<PathBuf> = places.iter().map(|p| p.path.clone()).collect();
    explorer.tree_reveal(&path, &roots);
    ui.data_mut(|d| {
        d.insert_temp(key, path.clone());
        d.insert_temp(key.with("scroll"), true);
    });
    (path, scroll)
}

/// What every row of one tree pass reads, and where the pass collects its result.
struct TreeWalk<'a> {
    explorer: &'a Explorer,
    /// The active folder, highlighted and scrolled to.
    current: &'a Path,
    scroll: bool,
    /// Top and bottom edge of each bookmark row, last frame and this frame (later rows are not laid out yet while dragging).
    last_bookmark_rows: Vec<(f32, f32)>,
    bookmark_rows: Vec<(f32, f32)>,
    action: &'a mut Option<Action>,
    actions: &'a mut Vec<crate::action::Action>,
}

/// Every shown, non-empty group: a draggable heading followed by its top-level folders.
fn place_groups(ui: &mut Ui, places: &[Place], walk: &mut TreeWalk<'_>) {
    let explorer = walk.explorer;
    ui.spacing_mut().item_spacing.y = 0.0;
    let bookmarks = bookmark_places(explorer.bookmarks());
    let tops_key = ui.scope_id().with("group-tops");
    let last_tops: Vec<(PlaceGroup, f32)> = ui.data(|d| d.get_temp(tops_key)).unwrap_or_default();
    let mut tops = Vec::new();
    let rows_key = tops_key.with("bookmark-rows");
    walk.last_bookmark_rows = ui.data(|d| d.get_temp(rows_key)).unwrap_or_default();
    walk.bookmark_rows.clear();
    for group in explorer.settings().sidebar_groups() {
        let places = if group == PlaceGroup::Bookmarks {
            &bookmarks[..]
        } else {
            places
        };
        if group == PlaceGroup::Servers {
            tops.push((group, ui.cursor().top()));
            server_group(ui, walk, &last_tops);
            continue;
        }
        if places.iter().all(|p| p.group != group) {
            continue;
        }
        tops.push((group, ui.cursor().top()));
        group_heading(ui, group, &last_tops, walk.action);
        group_rows(ui, walk, group, places);
    }
    let rows = std::mem::take(&mut walk.bookmark_rows);
    ui.data_mut(|d| {
        d.insert_temp(tops_key, tops);
        d.insert_temp(rows_key, rows);
    });
}

/// The Servers group is always shown, so its "+" is there to connect the first server.
fn server_group(ui: &mut Ui, walk: &mut TreeWalk<'_>, last_tops: &[(PlaceGroup, f32)]) {
    let heading = group_heading(ui, PlaceGroup::Servers, last_tops, walk.action);
    if server_sidebar::add_button(ui, heading) {
        walk.actions.push(crate::action::Action::ConnectToServer);
    }
    let mut event = None;
    server_sidebar::rows(ui, walk.explorer, &mut event, walk.actions);
    if let Some(event) = event {
        *walk.action = Some(Action::OpenServer(event));
    }
}

fn group_rows(ui: &mut Ui, walk: &mut TreeWalk<'_>, group: PlaceGroup, places: &[Place]) {
    let explorer = walk.explorer;
    for place in places.iter().filter(|p| p.group == group) {
        let title = place.title(explorer.settings().show_share_names);
        // Not yet checked counts as available.
        let bookmark = place.bookmark.map(|index| BookmarkRow {
            index,
            available: explorer.bookmark_available(index) != Some(false),
        });
        node(
            ui,
            walk,
            &title,
            &place.path,
            (bookmark, place.device.as_ref()),
            0,
        );
    }
}

/// The group heading. Dragging it onto another group's block moves the group there.
/// `tops` are the groups' top edges from the previous frame, as this frame's later groups are not laid out yet.
fn group_heading(
    ui: &mut Ui,
    group: PlaceGroup,
    tops: &[(PlaceGroup, f32)],
    action: &mut Option<Action>,
) -> Rect {
    ui.add_space(8.0);
    let heading = RichText::new(group.title()).color(ui.visuals().strong_text_color());
    let resp = ui
        .add(Label::new(heading).sense(Sense::drag()))
        .on_hover_cursor(CursorIcon::Grab);
    ui.add_space(4.0);
    drag_heading(ui, &resp, group, tops, action);
    resp.rect
}

fn drag_heading(
    ui: &mut Ui,
    resp: &Response,
    group: PlaceGroup,
    tops: &[(PlaceGroup, f32)],
    action: &mut Option<Action>,
) {
    if !resp.dragged() && !resp.drag_stopped() {
        return;
    }
    let Some(target) = ui
        .input(|i| i.pointer.interact_pos())
        .and_then(|p| drop_target(tops, p.y))
    else {
        return;
    };
    if resp.drag_stopped() {
        *action = (target.0 != group).then_some(Action::MoveGroup(group, target.0));
        return;
    }
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    let y = target.1;
    let line = Stroke::new(2.0, theme::accent());
    ui.painter().hline(ui.max_rect().x_range(), y, line);
}

/// The group whose block contains `y`, with the block's top edge.
fn drop_target(tops: &[(PlaceGroup, f32)], y: f32) -> Option<(PlaceGroup, f32)> {
    let hit = tops.iter().rev().find(|(_, top)| *top <= y);
    hit.or(tops.first()).copied()
}

fn apply(
    ui: &Ui,
    explorer: &mut Explorer,
    action: Action,
    actions: &mut Vec<crate::action::Action>,
) {
    match action {
        Action::Navigate(p) => explorer.navigate(p),
        Action::Toggle(p) => explorer.tree_toggle(p),
        Action::OpenInNewTab(p) => explorer.new_tab(p),
        Action::PasteInto(p) => explorer.paste(Some(p)),
        Action::Copy(p, cut) => explorer.copy_paths_to_clipboard(vec![p], cut),
        Action::CompressZip(p) => explorer.compress_path_to_zip(&p),
        Action::CopyPath(p) => ui.ctx().copy_text(p.display().to_string()),
        Action::Delete(p) => actions.push(crate::action::Action::DeletePaths(vec![p])),
        Action::Drop(sources, dest) => {
            let copy = dnd::copying(ui.ctx(), explorer.settings().drag_copy_modifier);
            explorer.drop_into(sources, &dest, copy);
        }
        Action::NotFound(p) => {
            let text = tr(
                "notice.folder_not_found",
                &[("path", &p.display().to_string())],
            );
            explorer.notify_error(text);
        }
        Action::AddBookmark(p) => explorer.add_bookmark(p),
        Action::RemoveBookmark(i) => explorer.remove_bookmark(i),
        Action::MoveBookmark(from, to) => explorer.move_bookmark(from, to),
        Action::RunDevice(device, action) => explorer.run_device_action(device, action),
        Action::OpenServer(Event::Open(id)) => explorer.open_server(&id, false),
        Action::OpenServer(Event::OpenRoot(root)) => explorer.navigate(Location::Remote(root)),
        Action::MoveGroup(group, target) => {
            let mut settings = explorer.settings().clone();
            settings.move_sidebar_group(group, target);
            explorer.set_settings(settings);
        }
    }
}

/// How a tree row looks; everything `paint_row` needs besides its rectangle.
struct RowLook<'a> {
    label: &'a str,
    path: &'a Path,
    depth: usize,
    selected: bool,
    /// A folder above the active one, on its path.
    ancestor: bool,
    hovered: bool,
    expanded: bool,
    has_chevron: bool,
    usable: bool,
    /// Capacity of a drive row, shown at its right edge.
    space: Option<SpaceInfo>,
    /// The row ends in an eject button, which the capacity text keeps clear of.
    eject: bool,
}

/// The row's folder and whether it can be used.
struct RowTarget<'a> {
    path: &'a Path,
    bookmark: Option<BookmarkRow>,
    device: Option<&'a Device>,
    usable: bool,
}

/// What a row stands for besides its folder: a bookmark or a device.
type RowKind<'a> = (Option<BookmarkRow>, Option<&'a Device>);

fn shows_chevron(children: Option<&Children>, usable: bool) -> bool {
    match children {
        None if !usable => false,
        None | Some(Children::Loading) => true,
        Some(Children::Loaded(c)) => !c.is_empty(),
        Some(Children::Failed(_)) => false,
    }
}

fn node(
    ui: &mut Ui,
    walk: &mut TreeWalk<'_>,
    label: &str,
    path: &Path,
    (bookmark, device): RowKind<'_>,
    depth: usize,
) -> Rect {
    let explorer = walk.explorer;
    let tree = explorer.tree();
    let expanded = tree.is_expanded(path);
    let usable = bookmark.is_none_or(|b| b.available) && device.is_none_or(|d| !d.offline);
    let target = RowTarget {
        path,
        bookmark,
        device,
        usable,
    };
    // An unavailable bookmark is never listed: a dead mount would stall the tree.
    let children = if usable { tree.children(path) } else { None };
    let has_chevron = shows_chevron(children, usable);

    let row_h = theme::row_height(22.0, explorer.settings().tree_font_size);
    // Only bookmark rows can be dragged (to reorder them).
    let sense = if bookmark.is_some() {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), sense);
    if let Some(b) = bookmark {
        bookmark_drag(ui, &resp, b.index, walk);
    }
    let selected = path == walk.current;
    if selected && walk.scroll {
        resp.scroll_to_me(None);
    }
    let space = drive_space(explorer, path, depth, bookmark.is_some());
    let look = RowLook {
        label,
        path,
        depth,
        selected,
        ancestor: !selected && walk.current.starts_with(path),
        hovered: resp.hovered(),
        expanded,
        has_chevron,
        usable,
        space: space.filter(|_| explorer.settings().show_free_space),
        eject: device.and_then(Device::eject_action).is_some(),
    };
    let chevron = paint_row(ui, rect, row_h, &look);
    row_input(&resp, walk, &target, has_chevron.then_some(chevron));
    eject_button(ui, rect, walk.action, device);
    if let Some(space) = space {
        resp.clone().on_hover_text(free_space::tooltip(space));
    }
    if let Some(space) = space.filter(|_| explorer.settings().show_free_space_bar) {
        free_space::bar(ui, rect, icon_left(rect, 0), space);
    }

    if expanded && let Some(Children::Loaded(kids)) = children {
        let step = child_rows(ui, walk, kids, depth);
        if let Some(step) = step {
            paint_path_step(ui, rect, depth, &step);
        }
    }
    rect
}

/// Free space of a top-level drive row. Bookmarks to a drive root are plain folder rows.
fn drive_space(
    explorer: &Explorer,
    path: &Path,
    depth: usize,
    bookmark: bool,
) -> Option<SpaceInfo> {
    if depth > 0 || bookmark {
        return None;
    }
    explorer.free_space(path)
}

/// Left edge of the folder icon of a row at `depth`.
fn icon_left(rect: Rect, depth: usize) -> f32 {
    rect.left() + 4.0 + depth as f32 * INDENT + CHEVRON_W + 2.0
}

/// The row below an ancestor that continues the path to the active folder.
struct PathStep {
    row: Rect,
    /// The row is the active folder itself.
    last: bool,
}

/// Lays out the child rows of an expanded folder; returns the one on the path to the active folder.
fn child_rows(
    ui: &mut Ui,
    walk: &mut TreeWalk<'_>,
    kids: &[TreeNode],
    depth: usize,
) -> Option<PathStep> {
    let mut step = None;
    for k in kids {
        let row = node(ui, walk, &k.name, &k.path, (None, None), depth + 1);
        if walk.current.starts_with(&k.path) {
            step = Some(PathStep {
                row,
                last: walk.current == k.path,
            });
        }
    }
    step
}

/// Draws the trail from an ancestor row down to the row on the path: a vertical line at the
/// ancestor's chevron column that ends in an arrow pointing at the next folder.
fn paint_path_step(ui: &Ui, parent: Rect, depth: usize, step: &PathStep) {
    let ppp = ui.pixels_per_point();
    // A 2 px stroke is sharp when its centre sits on a pixel edge; the line and the arrow share
    // one snapped position so they rasterise alike.
    let snap = |v: f32| (v * ppp).round() / ppp;
    let x = snap(parent.left() + 4.0 + depth as f32 * INDENT + CHEVRON_W / 2.0);
    // A trail, not a selection, so it stays quiet; only its last step is in the accent colour.
    let color = if step.last {
        theme::accent()
    } else {
        egui_theme::theme::colors(ui.ctx()).control
    };
    let scale = STEP_SIZE / 24.0;
    let origin = pos2(
        x - icons::PATH_STEP_STEM * scale,
        snap(step.row.center().y) - icons::PATH_STEP_BAR * scale,
    );
    let stroke = Stroke::new(2.0 / ppp, color);
    let (from, to) = (snap(parent.center().y + 6.0), origin.y + 4.0 * scale);
    ui.painter()
        .line_segment([pos2(x, from), pos2(x, to)], stroke);
    icons::paint_path_step(ui, origin, scale, stroke);
}

/// Click, drop and context menu of one row; `chevron` is the hit area of a shown chevron.
fn row_input(
    resp: &Response,
    walk: &mut TreeWalk<'_>,
    target: &RowTarget<'_>,
    chevron: Option<Rect>,
) {
    let path = target.path;
    let on_chevron = chevron.is_some_and(|c| {
        resp.interact_pointer_pos()
            .is_some_and(|p| p.x < c.right() + 1.0)
    });
    let single = walk.explorer.settings().tree_single_click;
    if let Some(clicked) = click_action(resp, path, target.usable, single, on_chevron) {
        *walk.action = Some(clicked);
    }
    if target.usable
        && let Some(sources) = dnd::target(resp, path)
    {
        *walk.action = Some(Action::Drop(sources.paths.clone(), path.to_path_buf()));
    }
    if let Some(reconnect) = reconnect_click(resp, target.device) {
        *walk.action = Some(reconnect);
    }
    resp.context_menu(|ui| context_menu(ui, walk.explorer, target, walk.action, walk.actions));
}

/// Clicking a remembered network drive that is offline tries to connect it again.
fn reconnect_click(resp: &Response, device: Option<&Device>) -> Option<Action> {
    let device = device.filter(|d| d.offline)?;
    resp.clicked()
        .then(|| Action::RunDevice(device.clone(), DeviceAction::Reconnect))
}

/// The eject button at the right edge of a removable device row.
fn eject_button(ui: &mut Ui, row: Rect, action: &mut Option<Action>, device: Option<&Device>) {
    let Some((device, eject)) = device.and_then(|d| Some((d, d.eject_action()?))) else {
        return;
    };
    let center = pos2(row.right() - EJECT_SLOT / 2.0, row.center().y);
    let slot = Rect::from_center_size(center, vec2(EJECT_SIZE + 4.0, EJECT_SIZE + 4.0));
    let id = ui.scope_id().with(("eject", &device.path));
    let resp = ui
        .interact(slot, id, Sense::click())
        .on_hover_text(action_label(eject));
    let color = if resp.hovered() {
        theme::text()
    } else {
        theme::dim()
    };
    if resp.hovered() {
        ui.painter().rect_filled(slot, 4.0, theme::panel_hi());
    }
    let icon = Rect::from_center_size(slot.center(), vec2(EJECT_SIZE, EJECT_SIZE));
    icons::glyph(ui, icon, lucide::EJECT, color);
    if resp.clicked() {
        *action = Some(Action::RunDevice(device.clone(), eject));
    }
}

fn action_icon(action: DeviceAction) -> Icon {
    match action {
        DeviceAction::SafelyRemove | DeviceAction::Eject | DeviceAction::Unmount => lucide::EJECT,
        DeviceAction::Disconnect => lucide::DISCONNECT,
        DeviceAction::Reconnect => Icon::REFRESH,
    }
}

fn action_label(action: DeviceAction) -> &'static str {
    match action {
        DeviceAction::SafelyRemove => t("cmd.safely_remove"),
        DeviceAction::Eject => t("cmd.eject"),
        DeviceAction::Unmount => t("cmd.unmount"),
        DeviceAction::Disconnect => t("cmd.disconnect_drive"),
        DeviceAction::Reconnect => t("cmd.reconnect"),
    }
}

/// Reorders bookmarks: dragging a row onto another row's slot moves it there.
fn bookmark_drag(ui: &Ui, resp: &Response, index: usize, walk: &mut TreeWalk<'_>) {
    walk.bookmark_rows
        .push((resp.rect.top(), resp.rect.bottom()));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    if !resp.dragged() && !resp.drag_stopped() {
        return;
    }
    let Some(to) = ui
        .input(|i| i.pointer.interact_pos())
        .and_then(|p| nearest_row(&walk.last_bookmark_rows, p.y))
    else {
        return;
    };
    if resp.drag_stopped() {
        *walk.action = (to != index).then_some(Action::MoveBookmark(index, to));
        return;
    }
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    let (top, bottom) = walk.last_bookmark_rows[to];
    let y = if to > index { bottom } else { top };
    ui.painter()
        .hline(resp.rect.x_range(), y, Stroke::new(2.0, theme::accent()));
}

/// Index of the row whose vertical span contains `y`, or the closest one.
fn nearest_row(rows: &[(f32, f32)], y: f32) -> Option<usize> {
    let gap = |(top, bottom): (f32, f32)| (top - y).max(y - bottom).max(0.0);
    (0..rows.len()).min_by(|a, b| gap(rows[*a]).total_cmp(&gap(rows[*b])))
}

/// Paints highlight, chevron, folder icon and label; returns the chevron's hit area.
fn paint_row(ui: &Ui, rect: Rect, row_h: f32, look: &RowLook) -> Rect {
    let painter = ui.painter().with_clip_rect(rect);
    row::background(ui, &painter, rect, look.selected, look.hovered);

    let x0 = rect.left() + 4.0 + look.depth as f32 * INDENT;
    let chevron = Rect::from_min_size(pos2(x0, rect.top()), vec2(CHEVRON_W, row_h));
    if look.has_chevron {
        paint_chevron(ui, chevron, look.expanded);
    }
    let icon_x = icon_left(rect, look.depth);
    paint_folder_icon(ui, rect, icon_x, look);
    let text_rect = if look.eject {
        Rect::from_min_max(rect.min, pos2(rect.right() - EJECT_SLOT, rect.bottom()))
    } else {
        rect
    };
    let label_right = look.space.map_or(text_rect.right(), |space| {
        free_space::paint_text(ui, &painter, text_rect, space)
    });
    paint_label(ui, &painter, rect, (icon_x + 16.0 + 6.0, label_right), look);
    chevron
}

fn paint_chevron(ui: &Ui, chevron: Rect, expanded: bool) {
    let g = if expanded {
        Icon::CHEVRON_DOWN
    } else {
        lucide::CHEVRON_RIGHT
    };
    let area = Rect::from_center_size(chevron.center(), vec2(16.0, 16.0));
    icons::glyph(ui, area, g, theme::dim());
}

fn paint_folder_icon(ui: &Ui, rect: Rect, icon_x: f32, look: &RowLook) {
    let icon = Rect::from_center_size(pos2(icon_x + 8.0, rect.center().y), vec2(16.0, 16.0));
    let name = look
        .path
        .file_name()
        .map_or_else(|| "root".to_owned(), |_| fx_app::display_name(look.path));
    icons::paint_folder(ui, icon, &name, look.expanded);
}

/// `span` is where the text may be, from its left edge to the right edge it must stay clear of.
fn paint_label(ui: &Ui, painter: &Painter, rect: Rect, span: (f32, f32), look: &RowLook) {
    let (text_x, right) = span;
    let color = match (look.usable, look.ancestor) {
        (false, _) => theme::dim(),
        (true, true) => theme::header_text(),
        (true, false) => theme::text(),
    };
    let color = row::text(ui, look.selected, color);
    let mut job = LayoutJob::simple_singleline(
        look.label.to_owned(),
        theme::tree_style().resolve(ui.style()),
        color,
    );
    job.wrap = TextWrapping::truncate_at_width((right - 4.0 - text_x).max(0.0));
    let galley = ui.painter().layout_job(job);
    painter.galley(
        pos2(text_x, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
}

/// What a click on the row does, if anything.
fn click_action(
    resp: &Response,
    path: &Path,
    usable: bool,
    single: bool,
    on_chevron: bool,
) -> Option<Action> {
    if !usable {
        return resp.clicked().then(|| Action::NotFound(path.to_path_buf()));
    }
    let path = path.to_path_buf();
    if resp.double_clicked() {
        // Single-click mode already navigated on the first click, so the second one expands.
        return Some(if single {
            Action::Toggle(path)
        } else {
            Action::Navigate(path)
        });
    }
    if !resp.clicked() {
        return None;
    }
    if on_chevron {
        return Some(Action::Toggle(path));
    }
    single.then_some(Action::Navigate(path))
}

fn context_menu(
    ui: &mut Ui,
    explorer: &Explorer,
    target: &RowTarget<'_>,
    action: &mut Option<Action>,
    actions: &mut Vec<crate::action::Action>,
) {
    builtin_items(ui, explorer, target, action, actions);
    if target.usable {
        let selection = explorer.menu_selection_folder(target.path);
        custom_menu::show(ui, explorer, selection, actions);
    }
}

fn builtin_items(
    ui: &mut Ui,
    explorer: &Explorer,
    target: &RowTarget<'_>,
    action: &mut Option<Action>,
    actions: &mut Vec<crate::action::Action>,
) {
    open_items(ui, target, action);
    ui.separator();
    if let Some(device) = target.device {
        return device_items(ui, device, target, action, actions);
    }
    bookmark_items(ui, explorer, target, action, actions);
    ui.separator();
    clipboard_items(ui, explorer, target, action);
    ui.separator();
    compress_items(ui, explorer, target, action, actions);
    change_items(ui, target, action, actions);
    ui.separator();
    properties_item(ui, target, actions);
}

fn properties_item(ui: &mut Ui, target: &RowTarget<'_>, actions: &mut Vec<crate::action::Action>) {
    let properties = &hint(Command::Properties);
    if menu::item(
        ui,
        Icon::INFO,
        t("cmd.properties"),
        properties,
        target.usable,
    ) {
        actions.push(crate::action::Action::PropertiesOf(vec![
            target.path.to_path_buf(),
        ]));
    }
}

fn open_items(ui: &mut Ui, target: &RowTarget<'_>, action: &mut Option<Action>) {
    let path = target.path.to_path_buf();
    if menu::item(ui, Icon::OPEN_FOLDER, t("cmd.open"), "", target.usable) {
        *action = Some(Action::Navigate(path.clone()));
    }
    if menu::item(
        ui,
        lucide::NEW_TAB,
        t("cmd.open_new_tab"),
        "",
        target.usable,
    ) {
        *action = Some(Action::OpenInNewTab(path));
    }
}

/// A device offers only what the OS offers for it, then its properties.
fn device_items(
    ui: &mut Ui,
    device: &Device,
    target: &RowTarget<'_>,
    action: &mut Option<Action>,
    actions: &mut Vec<crate::action::Action>,
) {
    let offered = device.actions();
    for act in &offered {
        if menu::item(ui, action_icon(*act), action_label(*act), "", true) {
            *action = Some(Action::RunDevice(device.clone(), *act));
        }
    }
    if !offered.is_empty() {
        ui.separator();
    }
    properties_item(ui, target, actions);
}

fn clipboard_items(
    ui: &mut Ui,
    explorer: &Explorer,
    target: &RowTarget<'_>,
    action: &mut Option<Action>,
) {
    let path = target.path;
    let movable = target.usable && Explorer::archive_folder_of(path).is_some();
    if menu::item(ui, lucide::CUT, t("cmd.cut"), &hint(Command::Cut), movable) {
        *action = Some(Action::Copy(path.to_path_buf(), true));
    }
    if menu::item(
        ui,
        Icon::COPY,
        t("cmd.copy"),
        &hint(Command::Copy),
        target.usable,
    ) {
        *action = Some(Action::Copy(path.to_path_buf(), false));
    }
    let paste = &hint(Command::Paste);
    if menu::item(
        ui,
        lucide::PASTE,
        t("cmd.paste"),
        paste,
        target.usable && explorer.can_paste(),
    ) {
        *action = Some(Action::PasteInto(path.to_path_buf()));
    }
    if menu::item(ui, Icon::COPY_PATH, t("cmd.copy_path"), "", true) {
        *action = Some(Action::CopyPath(path.to_path_buf()));
    }
}

fn compress_items(
    ui: &mut Ui,
    explorer: &Explorer,
    target: &RowTarget<'_>,
    action: &mut Option<Action>,
    actions: &mut Vec<crate::action::Action>,
) {
    let path = target.path;
    if !target.usable || Explorer::archive_folder_of(path).is_none() {
        return;
    }
    let name = explorer.quick_zip_name_of(path);
    let label = tr("cmd.compress_zip", &[("name", &name)]);
    if menu::item(
        ui,
        lucide::ARCHIVE,
        &label,
        &hint(Command::CompressZip),
        true,
    ) {
        *action = Some(Action::CompressZip(path.to_path_buf()));
    }
    if menu::item(
        ui,
        lucide::ARCHIVE,
        t("cmd.compress"),
        &hint(Command::Compress),
        true,
    ) {
        actions.push(crate::action::Action::CompressPath(path.to_path_buf()));
    }
    ui.separator();
}

fn change_items(
    ui: &mut Ui,
    target: &RowTarget<'_>,
    action: &mut Option<Action>,
    actions: &mut Vec<crate::action::Action>,
) {
    let path = target.path;
    let renamable = target.usable && Explorer::archive_folder_of(path).is_some();
    if menu::item(
        ui,
        Icon::PEN,
        t("cmd.rename"),
        &hint(Command::Rename),
        renamable,
    ) {
        actions.push(crate::action::Action::RenamePath(path.to_path_buf()));
    }
    if menu::item(
        ui,
        Icon::DISCARD,
        t("cmd.delete"),
        &hint(Command::Delete),
        true,
    ) {
        *action = Some(Action::Delete(path.to_path_buf()));
    }
}

fn bookmark_items(
    ui: &mut Ui,
    explorer: &Explorer,
    target: &RowTarget<'_>,
    action: &mut Option<Action>,
    actions: &mut Vec<crate::action::Action>,
) {
    let marked = explorer
        .bookmarks()
        .iter()
        .position(|b| b.path.as_local() == Some(target.path));
    if let Some(b) = target.bookmark
        && menu::item(ui, Icon::PEN, t("cmd.rename_bookmark"), "", true)
    {
        actions.push(crate::action::Action::RenameBookmark(b.index));
    }
    match marked {
        Some(i)
            if menu::item(
                ui,
                lucide::BOOKMARK_REMOVE,
                t("cmd.remove_bookmark"),
                "",
                true,
            ) =>
        {
            *action = Some(Action::RemoveBookmark(i));
        }
        None if menu::item(ui, lucide::BOOKMARK_ADD, t("cmd.add_bookmark"), "", true) => {
            *action = Some(Action::AddBookmark(target.path.to_path_buf()));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fx_app::Bookmark;

    #[test]
    fn a_folder_opened_before_the_places_arrive_is_revealed_once_they_do() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let folder = root.join("notes");
        std::fs::create_dir(&folder).unwrap();
        let mut harness = egui_kittest::Harness::new_ui_state(
            |ui, (explorer, places): &mut (Explorer, Vec<Place>)| {
                reveal_active(ui, explorer, places);
            },
            (Explorer::new(folder, || {}), Vec::new()),
        );
        harness.step();
        harness.state_mut().1 = bookmark_places(&[Bookmark {
            label: "Root".into(),
            path: Location::Local(root.clone()),
        }]);
        harness.step();
        assert!(harness.state().0.tree().is_expanded(&root));
    }
}
