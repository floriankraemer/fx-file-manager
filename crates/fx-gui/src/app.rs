//! eframe::App: polls the explorer, maps input to its methods, lays out the views.

use crate::action::{Action, Pane};
use crate::clipboard::{OsFiles, TextShortcuts, system_text};
use crate::command::{self, Command};
use crate::views::CONTENT_PADDING;
use crate::views::dialogs::{self, Dialog};
use crate::views::search::{self, Follow};
use crate::views::toast::Notices;
use crate::{theme, views};
use eframe::egui::{
    self, Context, DragAndDrop, Pos2, ViewportBuilder, ViewportCommand, ViewportId,
};
use egui_theme::widgets::bar_frame;
use fx_app::{
    Explorer, Language, LoadState, Notice, NoticeKind, Place, ServerAction, ServerFollowUp,
    ServerId, Settings, State, ViewMode, WindowId, i18n, relabel_places,
};
use fx_core::Location;
use std::collections::BTreeMap;
use std::path::PathBuf;
use views::dnd::{self, Dragged, DropArea};
use views::tab_drag::{self, Dragged as DraggedPart, DraggedItem, Landing, Placed};

/// Where the pointer sits in a window torn off a tab: over the first tab of its strip.
const TEAR_OFF_GRIP: egui::Vec2 = egui::vec2(100.0, 40.0);
/// The inner size of a window that has none saved.
pub(crate) const DEFAULT_WINDOW_SIZE: [f32; 2] = [1200.0, 750.0];
/// The width of the folder sidebar when none is saved.
const SIDEBAR_WIDTH: f32 = 240.0;
/// Tighter than the content padding, to leave the file list more room.
const CHROME_PADDING: i8 = 6;
/// Rows of a listing that no connection backs any more.
const STALE_OPACITY: f32 = 0.55;
const TRANSFER_REFRESH: std::time::Duration = std::time::Duration::from_millis(100);

/// UI state of one explorer window; the first one lives in the root viewport.
struct WindowUi {
    id: WindowId,
    dialog: Option<Dialog>,
    palette: Option<views::palette::State>,
    scroll_to_selection: bool,
    transfers: views::transfers::State,
    was_focused: bool,
    /// The last title sent to the window manager.
    title: String,
    path_edit: Option<views::toolbar::PathEdit>,
    search: views::search::State,
    /// The pane the user clicked last; it receives typed characters.
    pane: Pane,
    /// Tiles per row of the Icons view last frame; Up and Down move by this many.
    grid_columns: usize,
    /// Where the window opens, when it was made by dropping a tab outside every window.
    position: Option<Pos2>,
    /// The inner size the window opens with: the saved one, or the default.
    open_size: [f32; 2],
}

impl WindowUi {
    fn new(id: WindowId, was_focused: bool) -> Self {
        Self {
            id,
            dialog: None,
            palette: None,
            scroll_to_selection: false,
            transfers: views::transfers::State::default(),
            was_focused,
            title: String::new(),
            path_edit: None,
            search: views::search::State::default(),
            pane: Pane::default(),
            grid_columns: 1,
            position: None,
            open_size: DEFAULT_WINDOW_SIZE,
        }
    }
}

pub struct App {
    explorer: Explorer,
    places: Vec<Place>,
    windows: Vec<WindowUi>,
    /// The window that last had focus; it shows the toast and transfer conflicts.
    focused: WindowId,
    /// Set by Exit so closing the root window quits instead of promoting another window.
    quitting: bool,
    /// The settings window, shown natively while open.
    settings: Option<Box<views::settings::State>>,
    /// Whether the about window is open.
    about: bool,
    properties: views::properties::Windows,
    notices: Notices,
    applied_look: Look,
    keymap: command::Keymap,
    /// The `[keymap]` overrides `keymap` was resolved from.
    applied_keymap: BTreeMap<String, Vec<String>>,
    /// Receives the windows later launches ask for; `None` unless single-instance mode is on.
    instance: Option<fx_app::Primary>,
    /// A window to focus once its viewport exists, one frame after it was opened.
    focus_next: Option<WindowId>,
    /// Connection tests started from a server menu, with the name of the server, until their result is shown.
    server_tests: Vec<(u64, String)>,
}

/// What `theme::apply` and the translated texts depend on; a change re-applies them.
type Look = (String, Option<String>, f32, f32, Language);

fn look(s: &Settings) -> Look {
    (
        s.theme.clone(),
        s.font_family.clone(),
        s.list_font_size,
        s.tree_font_size,
        s.language,
    )
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        start: Option<PathBuf>,
        fallback: PathBuf,
        settings: Settings,
        state: State,
        instance: Option<fx_app::Primary>,
    ) -> Self {
        i18n::set_language(settings.language);
        fx_app::set_date_format(settings.date_format);
        let applied_look = look(&settings);
        theme::apply(&cc.egui_ctx, &settings);
        let ctx = cc.egui_ctx.clone();
        cc.egui_ctx.add_plugin(TextShortcuts {
            read_text: system_text,
        });
        let mut explorer =
            Explorer::with_state(start, fallback, settings, state, State::path(), move || {
                ctx.request_repaint()
            });
        explorer.set_system_clipboard(Box::new(OsFiles::new()));
        explorer.use_system_commands();
        let ids = explorer.window_ids();
        let first = ids[0];
        let windows = ids
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
                let mut window = WindowUi::new(id, i == 0);
                if let Some([w, h]) = explorer.window_size(id) {
                    window.open_size = [w as f32, h as f32];
                }
                window
            })
            .collect();
        let mut app = Self {
            explorer,
            places: Vec::new(),
            windows,
            focused: first,
            quitting: false,
            settings: None,
            about: false,
            properties: Default::default(),
            notices: Notices::default(),
            applied_look,
            keymap: command::Keymap::default(),
            applied_keymap: BTreeMap::new(),
            instance,
            focus_next: None,
            server_tests: Vec::new(),
        };
        if let Some(instance) = &app.instance {
            let ctx = cc.egui_ctx.clone();
            instance.set_waker(move || ctx.request_repaint());
        }
        app.explorer.refresh_places();
        app.apply_keymap();
        app
    }

    fn update_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.explorer.settings().clone();
        change(&mut settings);
        self.explorer.set_settings(settings);
    }

    /// Opens `dialog` in window `index` unless one is already showing there.
    fn open_dialog(&mut self, index: usize, dialog: Option<Dialog>) {
        let slot = &mut self.windows[index].dialog;
        if slot.is_none() {
            *slot = dialog;
        }
    }

    /// Runs an entry of a server menu and opens the dialog it leads to.
    fn run_server_action(&mut self, index: usize, id: &ServerId, action: ServerAction) {
        let name = self.explorer.server(id).map(|profile| profile.name.clone());
        match (self.explorer.run_server_action(id, action), name) {
            (Some(ServerFollowUp::Edit(id)), _) => {
                self.open_dialog(index, Dialog::edit_server(&self.explorer, &id));
            }
            (Some(ServerFollowUp::ConfirmDisconnect(id, _)), _) => {
                self.open_dialog(index, Some(Dialog::disconnect(id)));
            }
            (Some(ServerFollowUp::TestStarted(token)), Some(name)) => {
                self.server_tests.push((token, name));
            }
            _ => {}
        }
    }

    /// The strips above the listing; a lost connection also dims the rows below.
    fn banners(&mut self, ui: &mut egui::Ui) {
        if self.explorer.search().is_some() {
            return;
        }
        views::banner::device_unavailable(ui, &mut self.explorer, &self.places);
        if views::banner::connection_lost(ui, &mut self.explorer) {
            ui.multiply_opacity(STALE_OPACITY);
        }
    }

    /// Opens the saved servers when the settings asked for them.
    fn open_requested_server_list(&mut self) {
        let asked = self
            .settings
            .as_mut()
            .is_some_and(|s| s.take_manage_servers());
        let window = self.windows.iter().position(|w| w.id == self.focused);
        if let (true, Some(index)) = (asked, window) {
            self.open_dialog(index, Some(Dialog::servers()));
        }
    }

    /// Shows the result of each connection test that has finished.
    fn show_server_tests(&mut self) {
        let explorer = &mut self.explorer;
        let mut shown = None;
        self.server_tests.retain(|(token, name)| {
            let Some(result) = explorer.take_test_result(*token) else {
                return true;
            };
            shown = Some(test_notice(name, result));
            false
        });
        if let Some(notice) = shown {
            self.notices.push(notice);
        }
    }

    fn open_properties(&mut self, ctx: &Context) {
        let paths = selected_paths(&self.explorer);
        self.properties.open(ctx, &mut self.explorer, paths);
    }

    /// Asks first when the settings or `permanent` require it, otherwise deletes right away.
    fn delete(&mut self, index: usize, paths: Vec<PathBuf>, permanent: bool) {
        let settings = self.explorer.settings();
        let permanent =
            permanent || !settings.use_trash || self.explorer.must_delete_permanently(&paths);
        if permanent || settings.confirm_delete {
            let dialog = Dialog::delete_paths(paths, permanent);
            self.open_dialog(index, dialog);
        } else {
            self.explorer.delete_paths(paths, false);
        }
    }

    fn dispatch(&mut self, ctx: &Context, index: usize, action: Action) {
        match action {
            Action::OpenCommandPalette => self.open_palette(index),
            Action::NewFolder => self.open_dialog(index, Some(Dialog::new_folder(&self.explorer))),
            Action::Rename => {
                self.open_dialog(index, Dialog::rename_selection(ctx, &self.explorer));
            }
            Action::Delete { permanent } => self.delete_selection(index, permanent),
            Action::DeletePaths(paths) => self.delete(index, paths, false),
            Action::RenamePath(path) => self.open_dialog(index, Some(Dialog::rename_path(path))),
            Action::CloudPin(pin) => self.explorer.set_cloud_pin(pin),
            Action::Properties => self.open_properties(ctx),
            Action::PropertiesOf(paths) => self.properties.open(ctx, &mut self.explorer, paths),
            Action::CompressPath(path) => self.open_dialog(index, Dialog::compress_path(&path)),
            Action::Compress => self.open_dialog(index, Dialog::compress(&self.explorer)),
            #[cfg(windows)]
            Action::ConnectNetworkFolder => self.open_dialog(index, Some(Dialog::network_folder())),
            Action::ConnectToServer => self.open_dialog(index, Some(Dialog::connect())),
            Action::OpenUndoHistory => self.open_dialog(index, Some(Dialog::undo_history())),
            Action::ManageServers => self.open_dialog(index, Some(Dialog::servers())),
            Action::ServerMenu(id, action) => self.run_server_action(index, &id, action),
            Action::OpenSettings => self.open_settings(ctx, index),
            Action::NewWindow => self.new_window(ctx),
            Action::MoveGroupToNewWindow(group) => self.move_group_to_new_window(group),
            Action::MoveTabToNewWindow(tab) => self.move_tab_to_new_window(tab, None),
            Action::RenameBookmark(i) => {
                self.open_dialog(index, Dialog::rename_bookmark(&self.explorer, i));
            }
            Action::OpenAbout => self.open_about(ctx),
            Action::Exit => self.exit(ctx),
            Action::FocusPane(pane) => self.windows[index].pane = pane,
            Action::Search(action) => {
                let state = &mut self.windows[index].search;
                if search::execute(ctx, &mut self.explorer, state, action) == Follow::RootNotice {
                    self.open_dialog(index, Some(Dialog::SearchRoot));
                }
            }
            Action::SetShowHidden(show) => self.update_settings(|s| s.show_hidden = show),
            Action::TogglePreview => self.update_settings(|s| s.show_preview = !s.show_preview),
            Action::SetDensity(density) => self.update_settings(|s| s.density = density),
            Action::SetIconSize(size) => self.update_settings(|s| s.icon_size = size),
            action => dispatch_explorer(ctx, &mut self.explorer, action),
        }
    }

    fn delete_selection(&mut self, index: usize, permanent: bool) {
        let paths = selected_paths(&self.explorer);
        self.delete(index, paths, permanent);
    }

    fn open_about(&mut self, ctx: &Context) {
        if self.about {
            views::about::focus(ctx);
        }
        self.about = true;
    }

    fn exit(&mut self, ctx: &Context) {
        self.quitting = true;
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
    }

    /// Opens the command palette in window `index` unless a dialog or the settings are showing.
    fn open_palette(&mut self, index: usize) {
        if self.settings.is_none() && self.windows[index].dialog.is_none() {
            self.windows[index].palette = Some(views::palette::State::new());
        }
    }

    /// Shows the palette of window `index` and runs the command the user picked. Returns true if the selection moved.
    fn palette_frame(&mut self, ctx: &Context, index: usize, actions: &mut Vec<Action>) -> bool {
        let Some(state) = self.windows[index].palette.as_mut() else {
            return false;
        };
        match views::palette::show(ctx, state, &self.explorer) {
            views::palette::Outcome::Pending => false,
            views::palette::Outcome::Close => {
                self.windows[index].palette = None;
                false
            }
            views::palette::Outcome::Run(command) => {
                self.windows[index].palette = None;
                self.run(index, command, actions)
            }
        }
    }

    /// Focuses the settings window, or opens it unless window `index` shows a dialog.
    fn open_settings(&mut self, ctx: &Context, index: usize) {
        if self.settings.is_some() {
            views::settings::focus(ctx);
        } else if self.windows[index].dialog.is_none() {
            let state = views::settings::State::new(self.explorer.settings());
            self.settings = Some(Box::new(state));
        }
    }

    /// Opens the active folder in a new window.
    fn new_window(&mut self, ctx: &Context) {
        let location = self.explorer.active().location().clone();
        self.open_window_at(ctx, location);
    }

    /// Opens `path` in a new window and returns its id; without native windows it opens a tab and returns `None`.
    fn open_window_at(&mut self, ctx: &Context, location: Location) -> Option<WindowId> {
        if ctx.embed_viewports() {
            // No native multi-window support: a tab is the closest thing.
            self.explorer.new_tab(location);
            return None;
        }
        let id = self.explorer.open_window(location);
        self.windows.push(WindowUi::new(id, false));
        Some(id)
    }

    /// Opens a window for every launch that asked the running process to.
    fn open_requested_windows(&mut self, ctx: &Context) {
        let Some(instance) = &self.instance else {
            return;
        };
        for request in instance.drain() {
            let start = fx_app::start_dir(request.folder, self.explorer.settings());
            log::info!("single instance: opening {}", start.display());
            self.focus_next = self.open_window_at(ctx, start.into());
            ctx.send_viewport_cmd_to(
                ViewportId::ROOT,
                ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational),
            );
        }
    }

    /// Raises the window opened last frame; the window manager may still decline.
    fn focus_requested_window(&mut self, ctx: &Context) {
        if let Some(id) = self.focus_next.take() {
            self.focus_window(ctx, id);
        }
    }

    /// Only offered where windows are native, so there is no `embed_viewports` fallback.
    /// The window opens with the pointer at `at` over its tab strip, or where the window manager puts it.
    fn move_tab_to_new_window(&mut self, tab: u64, at: Option<Pos2>) {
        if let Some(id) = self.explorer.move_tab_to_new_window(tab) {
            let mut window = WindowUi::new(id, false);
            window.position = at.map(|p| p - TEAR_OFF_GRIP);
            self.windows.push(window);
        }
    }

    /// Only offered where windows are native, so there is no `embed_viewports` fallback.
    fn move_group_to_new_window(&mut self, group: u64) {
        if let Some(id) = self.explorer.move_group_to_new_window(group) {
            self.windows.push(WindowUi::new(id, false));
        }
    }

    /// Rebuilds the resolved keymap and the shortcut hints. Entries that cannot be used raise a notice.
    fn apply_keymap(&mut self) {
        let overrides = &self.explorer.settings().keymap;
        let (keymap, problems) = command::resolve(overrides);
        command::install_hints(overrides);
        self.keymap = keymap;
        self.applied_keymap = overrides.clone();
        if !problems.is_empty() {
            let text = fx_app::tr("notice.keymap_ignored", &[("entry", &problems.join(", "))]);
            self.notices.push(Notice {
                kind: NoticeKind::Error,
                text,
            });
        }
    }

    /// Runs `command` in window `index`. Returns true if the selection moved.
    fn run(&mut self, index: usize, command: Command, actions: &mut Vec<Action>) -> bool {
        let ex = &mut self.explorer;
        if ex.search().is_some() && command::needs_folder_listing(command) {
            return false;
        }
        if refused_in_archive(ex, command) {
            return false;
        }
        if let Some(action) = search::command_action(command, ex) {
            actions.push(Action::Search(action));
            return false;
        }
        if let Some(action) = command_action(command) {
            actions.push(action);
            return false;
        }
        let row = self.windows[index].grid_columns;
        run_on_explorer(ex, command, row)
    }

    /// Consumes the bound shortcuts and runs their commands. Returns true if the selection moved.
    fn handle_keys(&mut self, ctx: &Context, index: usize, actions: &mut Vec<Action>) -> bool {
        let typing = ctx.egui_wants_keyboard_input();
        let fired: Vec<Command> = ctx.input_mut(|i| {
            self.keymap
                .bindings
                .iter()
                .filter(|b| may_fire(b, typing))
                .filter(|b| i.consume_key(b.shortcut.modifiers, b.shortcut.key))
                .map(|b| b.command)
                .collect()
        });
        let mut moved = false;
        for command in fired {
            moved |= self.run(index, command, actions);
        }
        if !typing && self.explorer.search().is_none() {
            moved |= self.type_ahead(ctx, index);
        }
        moved
    }

    /// Forwards typed characters to the focused pane. Returns true if the listing selection moved.
    fn type_ahead(&mut self, ctx: &Context, index: usize) -> bool {
        let typed: Vec<String> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Text(text) => Some(text.clone()),
                    _ => None,
                })
                .collect()
        });
        let now = std::time::Instant::now();
        let mut moved = false;
        for text in typed {
            moved |= match self.windows[index].pane {
                Pane::Listing => self.explorer.active_mut().type_ahead(&text, now),
                Pane::Tree => {
                    let roots = views::sidebar::roots(&self.explorer, &self.places);
                    self.explorer.tree_type_ahead(&text, &roots, now);
                    false
                }
            };
        }
        moved
    }
}

/// While a text field has the keyboard only bindings that opt in and carry Ctrl, Cmd or Alt may fire.
fn may_fire(binding: &command::Binding, typing: bool) -> bool {
    let m = binding.shortcut.modifiers;
    !typing || (binding.command.def().while_typing && (m.ctrl || m.mac_cmd || m.alt))
}

/// The action a command raises, for commands that act through the view-model of the window.
fn command_action(command: Command) -> Option<Action> {
    Some(match command {
        Command::Rename => Action::Rename,
        Command::Delete => Action::Delete { permanent: false },
        Command::DeletePermanent => Action::Delete { permanent: true },
        Command::SelectAll => Action::SelectAll,
        Command::Copy => Action::Copy,
        Command::Cut => Action::Cut,
        Command::Paste => Action::Paste,
        Command::Undo => Action::Undo,
        Command::Redo => Action::Redo,
        Command::UndoHistory => Action::OpenUndoHistory,
        Command::NewFolder => Action::NewFolder,
        Command::Properties => Action::Properties,
        Command::ExtractHere => extract_selection(false),
        Command::ExtractToFolder => extract_selection(true),
        Command::CompressZip => Action::CompressZip,
        Command::Compress => Action::Compress,
        Command::NewWindow => Action::NewWindow,
        Command::TogglePreview => Action::TogglePreview,
        Command::AddTabToNewGroup => Action::NewTabGroup,
        Command::OpenSettings => Action::OpenSettings,
        Command::ConnectToServer => Action::ConnectToServer,
        Command::ManageServers => Action::ManageServers,
        Command::Palette => Action::OpenCommandPalette,
        Command::About => Action::OpenAbout,
        Command::Exit => Action::Exit,
        _ => return None,
    })
}

fn extract_selection(to_folder: bool) -> Action {
    Action::Extract {
        to_folder,
        whole: false,
    }
}

/// With nothing in `rows`, an archive being browsed is extracted entirely.
fn extract(ex: &mut Explorer, to_folder: bool, whole: bool) {
    let rows = if whole {
        Vec::new()
    } else {
        ex.active().selection()
    };
    if to_folder {
        ex.extract_to_folder(&rows);
    } else {
        ex.extract_here(&rows);
    }
}

/// Runs the commands that act on the explorer directly; `row` is how many entries a grid row holds.
/// Returns true if the selection moved.
fn run_on_explorer(ex: &mut Explorer, command: Command, row: usize) -> bool {
    let icons = ex.active().view_mode() == ViewMode::Icons;
    let step = if icons { row.max(1) as isize } else { 1 };
    match command {
        Command::NewTab => ex.new_tab(ex.active().location().clone()),
        Command::CloseTab => ex.close_tab(ex.active_index()),
        Command::NextTab => ex.cycle_tab(1),
        Command::PrevTab => ex.cycle_tab(-1),
        Command::Refresh => ex.refresh(),
        Command::Back => ex.back(),
        Command::Forward => ex.forward(),
        Command::Up => ex.up(),
        Command::ToggleBookmark => ex.toggle_bookmark_active(),
        Command::MoveDown => return move_selection(ex, step),
        Command::MoveUp => return move_selection(ex, -step),
        Command::MoveRight if icons => return move_selection(ex, 1),
        Command::MoveLeft if icons => return move_selection(ex, -1),
        Command::ViewDetails => ex.active_mut().set_view_mode(ViewMode::Details),
        Command::ViewIcons => ex.active_mut().set_view_mode(ViewMode::Icons),
        Command::OpenSelected => open_selected(ex),
        _ => {}
    }
    false
}

/// Executes the actions that only touch the explorer.
fn test_notice(name: &str, result: fx_app::TestResult) -> Notice {
    match result {
        Ok(took) => Notice {
            kind: NoticeKind::Info,
            text: fx_app::tr(
                "servers.test_ok",
                &[("name", name), ("time", &fx_app::format_millis(took))],
            ),
        },
        Err(error) => Notice {
            kind: NoticeKind::Error,
            text: fx_app::tr("servers.test_failed", &[("name", name), ("error", &error)]),
        },
    }
}

fn dispatch_explorer(ctx: &Context, ex: &mut Explorer, action: Action) {
    match action {
        Action::NewTabGroup => views::tabs::new_group(ctx, ex, ex.active().id()),
        Action::SelectAll => ex.active_mut().select_all(),
        Action::Refresh => ex.refresh(),
        Action::RunMenuEntry { index, selection } => ex.run_menu_entry(index, &selection),
        Action::Open(row) => ex.activate(row),
        Action::OpenInNewTab(row) => ex.open_in_new_tab(row),
        Action::ToggleBookmark(row) => toggle_bookmark(ex, row),
        Action::OpenWith(row) => ex.open_with(row),
        Action::OpenInSystem(row) => ex.open_in_system(row),
        Action::Extract { to_folder, whole } => extract(ex, to_folder, whole),
        Action::CompressZip => ex.compress_to_zip(&ex.active().selection()),
        Action::CopyPath => copy_paths(ctx, ex),
        Action::Copy => ex.copy_to_clipboard(&ex.active().selection(), false),
        Action::Cut => ex.copy_to_clipboard(&ex.active().selection(), true),
        Action::Paste => ex.paste(None),
        Action::Undo => ex.undo(),
        Action::Redo => ex.redo(),
        Action::PasteInto(row) => {
            let folder = ex.entry_path(row);
            ex.paste(folder);
        }
        Action::SetSort(sort) => ex.active_mut().set_sort(sort),
        Action::SetViewMode(mode) => ex.active_mut().set_view_mode(mode),
        _ => {}
    }
}

fn toggle_bookmark(ex: &mut Explorer, row: usize) {
    if let Some(path) = ex.entry_path(row) {
        ex.toggle_bookmark(path);
    }
}

fn selected_paths(ex: &Explorer) -> Vec<PathBuf> {
    ex.active()
        .selection()
        .into_iter()
        .filter_map(|row| ex.entry_path(row))
        .collect()
}

fn move_selection(ex: &mut Explorer, delta: isize) -> bool {
    ex.active_mut().move_selection(delta);
    true
}

fn open_selected(ex: &mut Explorer) {
    if let Some(row) = ex.active().selected() {
        ex.activate(row);
    }
}

/// Puts the paths of the selected entries on the clipboard, one per line.
fn copy_paths(ctx: &Context, ex: &Explorer) {
    let paths: Vec<String> = selected_paths(ex)
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    if !paths.is_empty() {
        ctx.copy_text(paths.join("\n"));
    }
}

/// Raises a focus change to `pane` when the user presses the primary button over its panel.
fn focus_on_press(ui: &egui::Ui, panel: &egui::Response, pane: Pane, actions: &mut Vec<Action>) {
    if ui.input(|i| i.pointer.primary_pressed()) && panel.contains_pointer() {
        actions.push(Action::FocusPane(pane));
    }
}

/// Covers the main window while settings is open; true when the user clicked it.
fn toolbar_frame(fill: egui::Color32) -> egui::Frame {
    bar_frame(fill).inner_margin(egui::Margin::symmetric(CONTENT_PADDING, CHROME_PADDING))
}

fn block_input(ctx: &Context) -> bool {
    let rect = ctx.content_rect();
    egui::Area::new(egui::Id::unique("settings-blocker"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.allocate_exact_size(rect.size(), egui::Sense::click()).1
        })
        .inner
        .clicked()
}

/// Carries out a drop of `item` on the tab strip of window `window`.
fn drop_tabs(
    ctx: &Context,
    explorer: &mut Explorer,
    item: DraggedPart,
    window: WindowId,
    landing: Landing,
) {
    match (item, landing) {
        (DraggedPart::Tab(tab), Landing::Gap { gap, group }) => {
            explorer.move_tab(tab, window, gap, group);
        }
        (DraggedPart::Tab(tab), Landing::Onto(onto)) => {
            if let Some(group) = explorer.group_tabs(tab, onto) {
                views::tabs::edit_group(ctx, window, group, true);
            }
        }
        (DraggedPart::Group(group), Landing::Gap { gap, .. }) => {
            explorer.move_group(group, window, gap);
        }
        // A group is never offered a tab to drop onto.
        (DraggedPart::Group(_), Landing::Onto(_)) => {}
    }
}

/// The viewport an extra window is shown in.
fn viewport_of(id: WindowId) -> ViewportId {
    ViewportId::from_hash_of(("window", id))
}

impl App {
    /// A fresh device probe is when a vanished device may be back, so a failed listing on one is tried again.
    fn retry_failed_listing(&mut self) {
        let tab = self.explorer.active();
        let failed = matches!(tab.state(), LoadState::Failed(_));
        if failed && Place::device_holding(&self.places, tab.path()).is_some() {
            self.explorer.refresh();
        }
    }

    /// The root window is being closed, not quit, while another window can take its place.
    fn root_close_hands_over(&self, ctx: &Context) -> bool {
        self.windows.len() > 1 && !self.quitting && ctx.input(|i| i.viewport().close_requested())
    }

    /// Handles the root window being closed while other windows exist: the next window takes its place.
    fn promote_next_window(&mut self, ctx: &Context) {
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        let gone = self.windows[0].id;
        self.move_root_to_next_window(ctx);
        self.explorer.close_window(gone);
    }

    /// Drops the first window's UI state and moves the root viewport to where the second window is.
    fn move_root_to_next_window(&mut self, ctx: &Context) {
        let next = viewport_of(self.windows[1].id);
        let (outer, inner) =
            ctx.input_for(next, |i| (i.viewport().outer_rect, i.viewport().inner_rect));
        self.windows.remove(0);
        if let Some(outer) = outer {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(outer.min));
        }
        if let Some(inner) = inner {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(inner.size()));
        }
    }

    /// Drops the UI of windows the explorer closed because their last tab was dragged away.
    fn forget_emptied_windows(&mut self, ctx: &Context) {
        let open = self.explorer.window_ids();
        if !open.contains(&self.windows[0].id) {
            self.move_root_to_next_window(ctx);
        }
        self.windows.retain(|w| open.contains(&w.id));
    }

    /// Draws and drives window `index`; `ui` belongs to the viewport that window is shown in.
    fn window_frame(&mut self, ui: &mut egui::Ui, index: usize) {
        let ctx = ui.ctx().clone();
        self.explorer.set_window(self.windows[index].id);
        self.track_focus(&ctx, index);
        dnd::forget_areas(&ctx);
        dnd::track_always(&ctx, self.windows.len() > 1);

        self.handle_input(&ctx, index);
        self.update_title(&ctx, index);
        self.remember_size(&ctx, index);

        let mut actions = Vec::new();
        self.panels(ui, index, &mut actions);
        self.overlays(&ctx, index);
        self.dispatch_all(&ctx, index, actions);
        self.drag_and_drop(&ctx, index);
    }

    /// Reports the inner size of window `index` so the next start can reopen it that large.
    fn remember_size(&mut self, ctx: &Context, index: usize) {
        let Some(inner) = ctx.input(|i| i.viewport().inner_rect) else {
            return;
        };
        let size = [inner.width().round() as u32, inner.height().round() as u32];
        self.explorer.set_window_size(self.windows[index].id, size);
    }

    fn update_title(&mut self, ctx: &Context, index: usize) {
        let title = format!("fx — {}", self.explorer.active().location());
        if self.windows[index].title == title {
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
        self.windows[index].title = title;
    }

    fn dispatch_all(&mut self, ctx: &Context, index: usize, actions: Vec<Action>) {
        for action in actions {
            self.dispatch(ctx, index, action);
        }
    }

    /// Runs the palette and the shortcuts of window `index`, then the actions they raised.
    fn handle_input(&mut self, ctx: &Context, index: usize) {
        let mut actions = Vec::new();
        let palette_moved = self.palette_frame(ctx, index, &mut actions);
        let keys_moved = self.is_idle(index) && self.handle_keys(ctx, index, &mut actions);
        self.windows[index].scroll_to_selection = palette_moved || keys_moved;
        self.dispatch_all(ctx, index, actions);
        let state = &mut self.windows[index].search;
        self.windows[index].scroll_to_selection |= state.take_reveal_scroll(&self.explorer);
    }

    /// No dialog, settings or palette takes the keyboard from window `index`.
    fn is_idle(&self, index: usize) -> bool {
        let window = &self.windows[index];
        window.dialog.is_none() && window.palette.is_none() && self.settings.is_none()
    }

    fn drag_and_drop(&mut self, ctx: &Context, index: usize) {
        self.highlight_drop_target(ctx, index);
        self.drop_os_files(ctx, index);
        self.hand_drag_to_os(ctx, index);
        self.finish_drag(ctx, index);
        tab_drag::highlight(ctx, &self.placed_windows(ctx), self.windows[index].id);
        self.finish_tab_drag(ctx, index);
    }

    fn placed_windows(&self, ctx: &Context) -> Vec<Placed> {
        (0..self.windows.len())
            .map(|i| tab_drag::placed(ctx, self.viewport_at(i), self.windows[i].id))
            .collect()
    }

    /// Moves a tab or group dragged out of window `index` once its button is released over a tab strip.
    fn finish_tab_drag(&mut self, ctx: &Context, index: usize) {
        let Some(dragged) = DragAndDrop::payload::<DraggedItem>(ctx) else {
            return;
        };
        if dragged.from != self.windows[index].id || !dnd::released(ctx, self.viewport_at(index)) {
            return;
        }
        let windows = self.placed_windows(ctx);
        if let Some((window, landing)) = tab_drag::target(ctx, &windows) {
            drop_tabs(ctx, &mut self.explorer, dragged.item, window, landing);
            self.focus_window(ctx, window);
        } else if let (DraggedPart::Tab(tab), Some(at)) =
            (dragged.item, tab_drag::outside_windows(ctx, &windows))
        {
            self.move_tab_to_new_window(tab, Some(at));
        }
        DragAndDrop::clear_payload(ctx);
        ctx.request_repaint();
    }

    fn focus_window(&mut self, ctx: &Context, id: WindowId) {
        let Some(index) = self.windows.iter().position(|w| w.id == id) else {
            return;
        };
        self.focused = id;
        ctx.send_viewport_cmd_to(self.viewport_at(index), ViewportCommand::Focus);
    }

    /// The viewport window `index` is shown in; the first window lives in the root viewport.
    fn viewport_at(&self, index: usize) -> ViewportId {
        if index == 0 {
            ViewportId::ROOT
        } else {
            viewport_of(self.windows[index].id)
        }
    }

    /// Where a drag from window `source` lands: a tree folder in any window, else a window's listing.
    fn drop_target(&self, ctx: &Context, source: usize, sources: &[PathBuf]) -> Option<DropArea> {
        let pointer = dnd::global_pointer(ctx, self.viewport_at(source))?;
        self.area_at(ctx, pointer, Some(self.viewport_at(source)), sources)
    }

    fn area_at(
        &self,
        ctx: &Context,
        pointer: Pos2,
        source: Option<ViewportId>,
        sources: &[PathBuf],
    ) -> Option<DropArea> {
        dnd::drop_target(
            pointer,
            &dnd::tree_folders(ctx),
            &self.window_areas(ctx),
            source,
            sources,
        )
    }

    /// Where files from outside fx land when they hover or drop on window `index`: the tree folder under
    /// the cursor if there is one, else the window's active folder.
    fn external_area(&self, ctx: &Context, index: usize) -> Option<DropArea> {
        let own = self.viewport_at(index);
        dnd::screen_pointer(ctx)
            .and_then(|pointer| self.area_at(ctx, pointer, None, &[]))
            .filter(|area| area.viewport == own)
            .or_else(|| {
                self.window_areas(ctx)
                    .into_iter()
                    .find(|area| area.viewport == own)
            })
    }

    /// Each window's active folder over its global content rectangle.
    fn window_areas(&self, ctx: &Context) -> Vec<DropArea> {
        (0..self.windows.len())
            .filter_map(|i| {
                let viewport = self.viewport_at(i);
                let rect = dnd::content_rect(ctx, viewport)?;
                let folder = self.explorer.window_folder(self.windows[i].id)?;
                let folder = folder.as_local()?.to_path_buf();
                Some(DropArea {
                    viewport,
                    folder,
                    rect,
                })
            })
            .collect()
    }

    /// Outlines what a drag would land on, while it hovers window `index`.
    fn highlight_drop_target(&self, ctx: &Context, index: usize) {
        let area = if dnd::os_hovering(ctx) {
            ctx.request_repaint();
            self.external_area(ctx, index)
        } else {
            self.internal_drop_area(ctx, index)
        };
        if let Some(area) = area {
            dnd::highlight(ctx, area.rect);
        }
    }

    /// Whether the drag from window `index` would land in fx now. Without a global pointer nobody can tell,
    /// so it is assumed to.
    fn drag_lands(&self, ctx: &Context, index: usize) -> bool {
        let own = self.viewport_at(index);
        let (Some(dragged), Some(pointer)) = (
            DragAndDrop::payload::<Dragged>(ctx),
            dnd::global_pointer(ctx, own),
        ) else {
            return true;
        };
        let windows = self.window_areas(ctx);
        dnd::lands(
            pointer,
            &dnd::tree_folders(ctx),
            &windows,
            own,
            &dragged.paths,
        )
    }

    /// The area a drag from another window would land on, when that lies in window `index`.
    fn internal_drop_area(&self, ctx: &Context, index: usize) -> Option<DropArea> {
        let dragged = DragAndDrop::payload::<Dragged>(ctx)?;
        let source = self.windows.iter().position(|w| w.id == dragged.from)?;
        if source == index {
            return None;
        }
        self.drop_target(ctx, source, &dragged.paths)
            .filter(|target| target.viewport == self.viewport_at(index))
    }

    /// Copies files dropped from outside fx into the tree folder or listing they landed on.
    fn drop_os_files(&mut self, ctx: &Context, index: usize) {
        let paths = dnd::os_dropped_paths(ctx);
        if paths.is_empty() {
            return;
        }
        if let Some(area) = self.external_area(ctx, index) {
            self.explorer.drop_into(paths, &area.folder, true);
        }
    }

    /// Passes a drag that started in window `index` to the operating system once the pointer
    /// leaves every fx window or reaches a program in front of one, so other programs can receive the files.
    fn hand_drag_to_os(&self, ctx: &Context, index: usize) {
        let Some(dragged) = DragAndDrop::payload::<Dragged>(ctx) else {
            return;
        };
        let on_server = dragged
            .paths
            .iter()
            .any(|path| fx_app::is_remote_path(path));
        if dragged.from != self.windows[index].id || dragged.in_archive || on_server {
            return;
        }
        let Some(pointer) = dnd::screen_pointer(ctx) else {
            return;
        };
        let areas = self.window_areas(ctx);
        let inside = areas.iter().any(|area| area.rect.contains(pointer));
        if inside && !dnd::over_other_program() {
            return;
        }
        DragAndDrop::clear_payload(ctx);
        dnd::start_external(dragged.paths.clone());
    }

    /// Ends a drag that started in window `index` once its button is released.
    /// Released over a tree folder or a listing of another window, the paths are copied or moved there.
    fn finish_drag(&mut self, ctx: &Context, index: usize) {
        let Some(dragged) = DragAndDrop::payload::<Dragged>(ctx) else {
            return;
        };
        if dragged.from != self.windows[index].id || !dnd::released(ctx, self.viewport_at(index)) {
            return;
        }
        if let Some(target) = self.drop_target(ctx, index, &dragged.paths) {
            let copy = dnd::copying(ctx, self.explorer.settings().drag_copy_modifier);
            self.explorer
                .drop_into(dragged.paths.clone(), &target.folder, copy);
        }
        DragAndDrop::clear_payload(ctx);
    }

    /// When window `index` gains focus, revalidates its folder and bookmarks and makes it the focused window.
    fn track_focus(&mut self, ctx: &Context, index: usize) {
        let focused = ctx.input(|i| i.focused);
        if focused && !self.windows[index].was_focused {
            self.explorer.revalidate();
            self.explorer.check_bookmarks();
            self.explorer.refresh_clipboard();
            self.explorer.refresh_free_space();
            self.explorer.reload_context_menu_if_changed();
            self.focused = self.windows[index].id;
        }
        self.windows[index].was_focused = focused;
    }

    /// The panels of window `index`: bars on top, status and transfers at the bottom, places and the file table.
    fn panels(&mut self, ui: &mut egui::Ui, index: usize, actions: &mut Vec<Action>) {
        let scroll_to_selection = self.windows[index].scroll_to_selection;
        let panel = ui.visuals().panel_fill;
        let menu_bar = bar_frame(panel).inner_margin(egui::Margin::symmetric(CONTENT_PADDING, 4));
        egui::Panel::top("menubar").frame(menu_bar).show(ui, |ui| {
            views::menubar::show(ui, &self.explorer, actions);
        });
        // No line below: the selected tab flows into the toolbar.
        egui::Panel::top("tabs")
            .frame(views::tabs::frame(ui.ctx()))
            .show_separator_line(false)
            .show(ui, |ui| {
                views::tabs::show(ui, &mut self.explorer, actions);
            });
        egui::Panel::top("toolbar")
            .frame(toolbar_frame(panel))
            .show_separator_line(false)
            .show(ui, |ui| {
                views::toolbar::show(
                    ui,
                    &mut self.explorer,
                    &mut self.windows[index].path_edit,
                    actions,
                );
            });
        views::search::bar(ui, &self.explorer, &mut self.windows[index].search, actions);
        // The command bar shares the padding of the toolbar above it, unless the search bar is between.
        let mut commands = toolbar_frame(panel);
        if self.explorer.search().is_none() {
            commands.inner_margin.top = 0;
        }
        egui::Panel::top("commands").frame(commands).show(ui, |ui| {
            views::commandbar::show(ui, &self.explorer, actions);
        });
        egui::Panel::bottom("status")
            .frame(bar_frame(panel))
            .show(ui, |ui| {
                views::status::show(ui, &self.explorer, actions);
            });
        if self.explorer.has_transfers() {
            egui::Panel::bottom("transfers")
                .frame(bar_frame(panel))
                .show(ui, |ui| {
                    let state = &mut self.windows[index].transfers;
                    views::transfers::show(ui, &mut self.explorer, state);
                });
        }
        let width = self
            .explorer
            .sidebar_width()
            .map_or(SIDEBAR_WIDTH, |w| w as f32);
        let tree = egui::Panel::left("places")
            .frame(bar_frame(panel).inner_margin(CHROME_PADDING))
            .default_size(width)
            .show(ui, |ui| {
                views::sidebar::show(ui, &mut self.explorer, &self.places, actions);
            });
        self.explorer
            .set_sidebar_width(tree.response.rect.width().round() as u32);
        focus_on_press(ui, &tree.response, Pane::Tree, actions);
        if self.explorer.settings().show_preview {
            egui::Panel::right("preview")
                .default_size(320.0)
                .resizable(true)
                .frame(views::preview::frame())
                .show(ui, |ui| views::preview::show(ui, &mut self.explorer));
        }
        let listing = egui::CentralPanel::default()
            .frame(bar_frame(theme::bg()))
            .show(ui, |ui| {
                self.banners(ui);
                if self.explorer.search().is_some() {
                    let state = &mut self.windows[index].search;
                    views::search::results(ui, &mut self.explorer, state, actions);
                } else if self.explorer.active().view_mode() == ViewMode::Icons {
                    let columns =
                        views::grid::show(ui, &mut self.explorer, scroll_to_selection, actions);
                    self.windows[index].grid_columns = columns;
                } else {
                    views::table::show(ui, &mut self.explorer, scroll_to_selection, actions);
                }
            });
        focus_on_press(ui, &listing.response, Pane::Listing, actions);
    }

    /// What floats over window `index`: drag feedback, its dialog, the settings blocker and the toast.
    fn overlays(&mut self, ctx: &Context, index: usize) {
        let modifier = self.explorer.settings().drag_copy_modifier;
        dnd::feedback(ctx, modifier, self.drag_lands(ctx, index));
        if let Some(dialog) = &mut self.windows[index].dialog
            && dialogs::show(ctx, dialog, &mut self.explorer)
        {
            self.windows[index].dialog = None;
        }
        let no_dialog = self.windows[index].dialog.is_none();
        if self.settings.as_ref().is_some_and(|s| !s.embedded()) && no_dialog && block_input(ctx) {
            views::settings::focus(ctx);
        }
        if self.focused == self.windows[index].id {
            self.notices.show(ctx);
        }
    }

    /// Shows the extra windows in their own viewports. Returns the ones the user closed.
    fn show_extra_windows(&mut self, ctx: &Context) -> Vec<WindowId> {
        let mut closed = Vec::new();
        for index in 1..self.windows.len() {
            if self.show_extra_window(ctx, index) {
                closed.push(self.windows[index].id);
            }
        }
        closed
    }

    /// Shows window `index` in its viewport. Returns true when the user closed it.
    fn show_extra_window(&mut self, ctx: &Context, index: usize) -> bool {
        let mut builder = ViewportBuilder::default()
            .with_title("fx")
            .with_inner_size(self.windows[index].open_size);
        if let Some(position) = self.windows[index].position {
            builder = builder.with_position(position);
        }
        let viewport = viewport_of(self.windows[index].id);
        ctx.show_viewport_immediate(viewport, builder, |ui, _class| {
            self.window_frame(ui, index);
            ui.ctx().input(|i| i.viewport().close_requested())
        })
    }

    /// Falls back to the first window when the focused one is gone.
    fn keep_focus_valid(&mut self) {
        if !self.windows.iter().any(|w| w.id == self.focused) {
            self.focused = self.windows[0].id;
        }
    }

    /// Gives the focused window the pending transfer conflict, unless it shows a dialog already.
    fn offer_conflict(&mut self) {
        if let Some(window) = self.windows.iter_mut().find(|w| w.id == self.focused)
            && window.dialog.is_none()
        {
            window.dialog = Dialog::conflict(&self.explorer);
        }
    }

    /// Re-applies what depends on changed settings: date format, keymap, language, theme and fonts.
    fn apply_settings(&mut self, ctx: &Context) {
        fx_app::set_date_format(self.explorer.settings().date_format);
        if self.explorer.settings().keymap != self.applied_keymap {
            self.apply_keymap();
        }
        let current = look(self.explorer.settings());
        if current == self.applied_look {
            return;
        }
        if current.4 != self.applied_look.4 {
            log::info!("language changed to {:?}", current.4);
            self.apply_language(current.4);
        }
        if current.0 != self.applied_look.0 {
            log::info!("theme changed to {}", current.0);
        }
        theme::apply(ctx, self.explorer.settings());
        self.applied_look = current;
    }

    fn apply_language(&mut self, language: Language) {
        i18n::set_language(language);
        relabel_places(&mut self.places);
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.explorer.save_session();
    }

    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.explorer.poll();
        self.properties.poll(ctx, &mut self.explorer);
        if let Some(mut places) = self.explorer.take_places() {
            relabel_places(&mut places);
            self.places = places;
            self.retry_failed_listing();
        }
        // Folders without change notifications are polled, which needs a tick while idle.
        if self.explorer.needs_idle_tick() {
            ctx.request_repaint_after(fx_app::REVALIDATE_INTERVAL);
        }
        if self.explorer.transfers_active() {
            // Progress is sampled, not pushed: 10 Hz is smooth and costs nothing.
            ctx.request_repaint_after(TRANSFER_REFRESH);
        }
        if self.root_close_hands_over(ctx) {
            self.promote_next_window(ctx);
        }
        self.focus_requested_window(ctx);
        self.open_requested_windows(ctx);
        self.keep_focus_valid();
        self.explorer.set_window(self.focused);
        self.offer_conflict();
        self.apply_settings(ctx);
        self.show_server_tests();
        if let Some(notice) = self.explorer.take_notice() {
            self.notices.push(notice);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.window_frame(ui, 0);

        for id in self.show_extra_windows(&ctx) {
            self.windows.retain(|w| w.id != id);
            self.explorer.close_window(id);
        }
        self.forget_emptied_windows(&ctx);
        self.keep_focus_valid();

        // Settings acts on the folder of the window that was focused last.
        self.explorer.set_window(self.focused);
        if let Some(state) = &mut self.settings
            && views::settings::show(&ctx, &mut self.explorer, state)
        {
            self.settings = None;
        }
        self.open_requested_server_list();
        if self.about && views::about::show(&ctx) {
            self.about = false;
        }
        self.properties.show(&ctx);
        views::thumbs::end_frame(&ctx, &mut self.explorer);
        views::icons::end_frame(&ctx);
    }
}

/// Commands that would open a dialog or search bar inside an archive explain themselves instead.
fn refused_in_archive(explorer: &mut Explorer, command: Command) -> bool {
    if explorer.active_archive().is_none() || !command::opens_ui(command) {
        return false;
    }
    match command {
        Command::Search => explorer.explain_unavailable_in_archive(),
        _ => explorer.explain_read_only(),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_undo_never_fires_while_a_text_field_has_the_keyboard() {
        let (keymap, _) = command::resolve(&BTreeMap::new());
        let undoing = keymap
            .bindings
            .iter()
            .filter(|b| matches!(b.command, Command::Undo | Command::Redo));
        let mut count = 0;
        for binding in undoing {
            assert!(may_fire(binding, false));
            assert!(!may_fire(binding, true), "{:?}", binding.command);
            count += 1;
        }
        assert_eq!(count, 3);
    }

    #[test]
    fn shortcuts_refused_in_an_archive_say_why() {
        let (mut explorer, dir) = crate::test_support::archive_explorer("shortcuts");
        assert!(!refused_in_archive(&mut explorer, Command::Delete));
        explorer.navigate(dir.join("alpha.zip"));
        crate::test_support::wait_for(&mut explorer, |e| e.active_archive().is_some());
        while explorer.take_notice().is_some() {}
        for (command, notice) in [
            (Command::Rename, "notice.archive_read_only"),
            (Command::Delete, "notice.archive_read_only"),
            (Command::DeletePermanent, "notice.archive_read_only"),
            (Command::NewFolder, "notice.archive_read_only"),
            (Command::Search, "notice.archive_unavailable"),
        ] {
            assert!(refused_in_archive(&mut explorer, command));
            let got = explorer.take_notice().map(|n| n.text);
            assert_eq!(got.as_deref(), Some(fx_app::t(notice)), "{command:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn drops_on_the_strip_move_and_group_tabs() {
        let dir = std::env::temp_dir();
        let mut explorer = Explorer::new(dir.clone(), || {});
        explorer.new_tab(dir.clone());
        explorer.new_tab(dir);
        let ids: Vec<u64> = explorer.tabs().iter().map(|t| t.id()).collect();
        let window = explorer.window();
        let ctx = Context::default();
        let land = |ex: &mut Explorer, item, landing| {
            drop_tabs(&ctx, ex, item, window, landing);
            ex.tabs()
                .iter()
                .map(|t| (t.id(), t.group()))
                .collect::<Vec<_>>()
        };
        let tabs = land(
            &mut explorer,
            DraggedPart::Tab(ids[2]),
            Landing::Onto(ids[0]),
        );
        let group = tabs[0].1.expect("grouped");
        assert_eq!(tabs[1], (ids[2], Some(group)));
        let end = Landing::Gap {
            gap: 3,
            group: None,
        };
        let tabs = land(&mut explorer, DraggedPart::Group(group), end);
        assert_eq!(tabs[0], (ids[1], None));
        let join = Landing::Gap {
            gap: 1,
            group: Some(group),
        };
        let tabs = land(&mut explorer, DraggedPart::Tab(ids[1]), join);
        assert!(tabs.iter().all(|t| t.1 == Some(group)), "{tabs:?}");
    }
}
