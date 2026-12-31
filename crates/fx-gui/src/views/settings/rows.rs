//! The form groups of the settings pages and the rows they draw.

use super::form::Form;
use super::{Category, context_menu};
use crate::theme;
use crate::views::controls;
use eframe::egui::{self, Align, Id, Layout, TextEdit, Ui, vec2};
use egui_theme::icons::Icon;
use egui_theme::settings::rows::{Row, choice_row, line, slider_row, toggle_row, warning};
use egui_theme::settings::{ThemeChoice, theme_tiles};
use egui_theme::theme::{CONTROL_HEIGHT, GAP};
use egui_theme::widgets::{Button, ValueSlider};
use fx_app::{
    ConflictChoice, DEFAULT_THEME, DateFormat, Density, DragModifier, FolderOrder, GlobScopeChoice,
    Language, ListColumn, MAX_FONT_SIZE, MAX_ICON_SIZE, MIN_FONT_SIZE, MIN_ICON_SIZE,
    MIN_RESULT_CAP, PlaceGroup, ReopenFolder, Settings, TabTitle, ViewMode, open_with_system, t,
};
use std::path::PathBuf;

/// The worker override goes up to robocopy's `/MT` maximum.
const MAX_COPY_WORKERS: u32 = 128;
/// Upper bounds of the server timeouts, in seconds, of the parallel transfers and of the preview limit.
const MAX_SECONDS: u64 = 3_600;
const MAX_PARALLEL_TRANSFERS: usize = 16;
const MAX_PREVIEW_LIMIT_MB: u64 = 4_096;
/// Upper bound of the result limit field; a list this long already holds every file of a large disk.
const MAX_RESULT_CAP: usize = 100_000_000;
const ICON_SIZE_STEP: u32 = 16;
const NUMBER_WIDTH: f32 = 96.0;
/// The start folder field with the button beside it.
const FOLDER_WIDTH: f32 = 420.0;

/// A titled box of rows.
pub(super) struct Section {
    pub(super) page: Category,
    /// Catalog key of the title.
    pub(super) title: &'static str,
    /// Catalog keys of the row names, for search.
    pub(super) rows: &'static [&'static str],
    /// Search words no row name has.
    pub(super) words: &'static [&'static str],
    pub(super) show: fn(&mut Ui, &mut Form),
}

const fn section(
    page: Category,
    title: &'static str,
    rows: &'static [&'static str],
    show: fn(&mut Ui, &mut Form),
) -> Section {
    Section {
        page,
        title,
        rows,
        words: &[],
        show,
    }
}

pub(super) const SECTIONS: &[Section] = &[
    section(
        Category::General,
        "settings.group.interface",
        &["settings.language"],
        language_rows,
    ),
    section(
        Category::General,
        "settings.group.startup",
        &["settings.start_folder", "settings.restore_session"],
        startup_rows,
    ),
    section(
        Category::General,
        "settings.group.files",
        &["settings.show_hidden", "settings.show_preview"],
        files_rows,
    ),
    Section {
        page: Category::Appearance,
        title: "settings.group.theme",
        rows: &[
            "settings.theme",
            "settings.open_themes",
            "settings.reload_themes",
            "settings.density",
        ],
        words: &["color", "colour", "dark", "light"],
        show: theme_rows,
    },
    section(
        Category::Appearance,
        "settings.group.columns",
        &[
            "settings.ext_column",
            "settings.size_column",
            "settings.modified_column",
            "settings.created_column",
            "settings.age_column",
        ],
        column_rows,
    ),
    section(
        Category::Appearance,
        "settings.group.sidebar",
        &[
            #[cfg(windows)]
            "settings.share_names",
            "settings.show_free_space_bar",
            "settings.show_free_space",
            "settings.show_places",
            "settings.show_bookmarks",
            "settings.show_servers",
            "settings.show_devices",
            "settings.show_network",
            #[cfg(windows)]
            "settings.show_wsl",
        ],
        sidebar_rows,
    ),
    section(
        Category::Fonts,
        "settings.group.font",
        &["settings.font_family"],
        font_rows,
    ),
    section(
        Category::Fonts,
        "settings.group.sizes",
        &["settings.list_font_size", "settings.tree_font_size"],
        size_rows,
    ),
    section(
        Category::Listing,
        "settings.group.sorting",
        &["settings.folder_order"],
        sorting_rows,
    ),
    section(
        Category::Listing,
        "settings.group.display",
        &["settings.date_format"],
        display_rows,
    ),
    section(
        Category::Listing,
        "settings.group.icon_view",
        &[
            "settings.default_view",
            "settings.icon_size",
            "settings.thumbnails",
            "settings.thumbnails_on_network",
        ],
        icon_view_rows,
    ),
    section(
        Category::Listing,
        "settings.group.performance",
        &["settings.preload"],
        preload_rows,
    ),
    section(
        Category::Behavior,
        "settings.group.clicks",
        &["settings.tree_single_click", "settings.list_single_click"],
        click_rows,
    ),
    section(
        Category::Behavior,
        "settings.group.drag_drop",
        &["settings.drag_copy_modifier"],
        drag_rows,
    ),
    section(
        Category::Behavior,
        "settings.group.windows",
        &["settings.single_instance"],
        window_rows,
    ),
    section(
        Category::Behavior,
        "settings.group.deleting",
        &["settings.use_trash", "settings.confirm_delete"],
        delete_rows,
    ),
    section(
        Category::Transfers,
        "settings.group.conflicts",
        &["settings.conflict_policy"],
        conflict_rows,
    ),
    section(
        Category::Transfers,
        "settings.group.performance",
        &["settings.copy_workers"],
        worker_rows,
    ),
    section(
        Category::Transfers,
        "settings.group.safety",
        &["settings.verify_copies"],
        safety_rows,
    ),
    section(
        Category::Search,
        "settings.group.search",
        &[
            "settings.search_result_cap",
            "settings.search_glob_scope",
            "settings.search_case_sensitive",
            "settings.search_warn_root",
        ],
        search_rows,
    ),
    section(
        Category::Servers,
        "settings.cat.servers",
        &[
            "settings.servers_tab_title",
            "settings.servers_reopen",
            "settings.servers_ssh_hosts",
            "settings.servers_restore_tabs",
            "settings.servers_connect_timeout",
            "settings.servers_keepalive",
            "settings.servers_parallel",
            "settings.servers_thumbnails",
            "settings.servers_preview_limit",
            "settings.servers_saved",
        ],
        server_rows,
    ),
    section(
        Category::ContextMenu,
        "settings.group.menu_entries",
        &["menu_editor.add", "menu_editor.open_file"],
        context_menu::list_rows,
    ),
    section(
        Category::ContextMenu,
        "settings.group.menu_entry",
        &[
            "menu_editor.label",
            "menu_editor.icon",
            "menu_editor.group",
            "menu_editor.applies_to",
            "menu_editor.ext",
            "menu_editor.glob",
            "menu_editor.count",
            "menu_editor.os",
            "menu_editor.command",
            "menu_editor.shell",
            "menu_editor.wait",
        ],
        context_menu::entry_rows,
    ),
    section(
        Category::ContextMenu,
        "settings.group.menu_other",
        &["menu_editor.drop_ins"],
        context_menu::other_rows,
    ),
];

fn switch(ui: &mut Ui, key: &'static str, on: &mut bool) {
    toggle_row(ui, Row::new(t(key)), on);
}

fn noted_switch(ui: &mut Ui, key: &'static str, note: &'static str, on: &mut bool) {
    toggle_row(ui, Row::new(t(key)).help(t(note)), on);
}

/// A list of `choices`, each shown as `text(choice)`.
fn choose<T: Copy + PartialEq>(
    ui: &mut Ui,
    row: Row,
    id: &'static str,
    value: &mut T,
    choices: &[T],
    text: impl Fn(T) -> &'static str,
) {
    let options: Vec<(T, String)> = choices.iter().map(|&c| (c, text(c).to_owned())).collect();
    choice_row(ui, row, id, value, &options);
}

/// A number whose range is too large for a slider.
fn number<N: egui::emath::Numeric>(
    ui: &mut Ui,
    row: Row,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    suffix: &'static str,
) {
    row.show(ui, NUMBER_WIDTH, |ui, name| {
        let field = egui::DragValue::new(value).range(range).suffix(suffix);
        ui.add(field).labelled_by(name);
    });
}

fn language_rows(ui: &mut Ui, f: &mut Form) {
    let language = f.draft.language;
    let missing = language.needs_cjk() && !theme::cjk_font_found();
    let row = Row::new(t("settings.language")).error(missing.then(|| t("settings.cjk_missing")));
    let value = &mut f.draft.language;
    choose(ui, row, "language", value, &Language::ALL, language_name);
}

fn startup_rows(ui: &mut Ui, f: &mut Form) {
    let row = Row::new(t("settings.start_folder"));
    row.show(ui, FOLDER_WIDTH, |ui, name| start_folder(ui, name, f));
    switch(ui, "settings.restore_session", &mut f.draft.restore_session);
}

fn start_folder(ui: &mut Ui, name: Id, f: &mut Form) {
    let size = vec2(FOLDER_WIDTH.min(ui.available_width()), CONTROL_HEIGHT);
    let layout = Layout::right_to_left(Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        let button = Button::new(t("settings.use_current"));
        let used = ui.add(button).clicked();
        if used {
            f.start_text.clear();
            f.start_text.push_str(f.current_folder);
        }
        let width = ui.available_width();
        let field = TextEdit::singleline(f.start_text)
            .hint_text(t("settings.home_folder"))
            .desired_width(width)
            .min_size(vec2(width, CONTROL_HEIGHT))
            .align(egui::Align2::LEFT_CENTER);
        if ui.add(field).labelled_by(name).changed() || used {
            let folder = f.start_text.trim();
            f.draft.start_folder = (!folder.is_empty()).then(|| PathBuf::from(folder));
        }
    });
}

fn files_rows(ui: &mut Ui, f: &mut Form) {
    switch(ui, "settings.show_hidden", &mut f.draft.show_hidden);
    switch(ui, "settings.show_preview", &mut f.draft.show_preview);
}

/// The theme tiles, the buttons for the user theme folder and the density.
fn theme_rows(ui: &mut Ui, f: &mut Form) {
    line(ui, |ui| tiles(ui, &mut f.draft.theme));
    line(ui, |ui| theme_folder_buttons(ui, f.draft));
    choose(
        ui,
        Row::new(t("settings.density")),
        "density",
        &mut f.draft.density,
        &[Density::Compact, Density::Comfortable],
        density_text,
    );
}

fn tiles(ui: &mut Ui, stored: &mut String) {
    let themes = theme::themes();
    let choices: Vec<ThemeChoice> = themes
        .iter()
        .map(|th| ThemeChoice {
            id: th.id.clone(),
            name: theme::display_name(th),
            previews: vec![th.palette],
        })
        .collect();
    let known = themes.iter().any(|th| th.id == *stored);
    let before = if known {
        stored.clone()
    } else {
        DEFAULT_THEME.to_owned()
    };
    let mut picked = before.clone();
    theme_tiles(ui, &choices, &mut picked);
    if picked != before {
        *stored = picked;
    }
}

fn theme_folder_buttons(ui: &mut Ui, draft: &mut Settings) {
    ui.horizontal_wrapped(|ui| {
        let open = Button::new(t("settings.open_themes")).icon(Icon::OPEN_FOLDER);
        if ui.add(open).clicked() {
            open_themes_dir();
        }
        let reload = Button::new(t("settings.reload_themes")).icon(Icon::REFRESH);
        if ui.add(reload).clicked() {
            theme::reload();
            theme::apply(ui.ctx(), draft);
        }
    });
}

fn density_text(density: Density) -> &'static str {
    match density {
        Density::Compact => t("density.compact"),
        Density::Comfortable => t("density.comfortable"),
    }
}

fn column_rows(ui: &mut Ui, f: &mut Form) {
    let columns = [
        ("settings.ext_column", ListColumn::Ext),
        ("settings.size_column", ListColumn::Size),
        ("settings.modified_column", ListColumn::Modified),
        ("settings.created_column", ListColumn::Created),
        ("settings.age_column", ListColumn::Age),
    ];
    for (key, column) in columns {
        column_switch(ui, f.draft, key, column);
    }
}

fn column_switch(ui: &mut Ui, draft: &mut Settings, key: &'static str, column: ListColumn) {
    let mut shown = draft.column_shown(column);
    let before = shown;
    switch(ui, key, &mut shown);
    if shown != before {
        draft.set_column_shown(column, shown);
    }
}

fn sidebar_rows(ui: &mut Ui, f: &mut Form) {
    // Only Windows maps network shares to drive letters.
    #[cfg(windows)]
    switch(ui, "settings.share_names", &mut f.draft.show_share_names);
    let bar = &mut f.draft.show_free_space_bar;
    switch(ui, "settings.show_free_space_bar", bar);
    noted_switch(
        ui,
        "settings.show_free_space",
        "settings.show_free_space_note",
        &mut f.draft.show_free_space,
    );
    let groups = [
        ("settings.show_places", PlaceGroup::Places),
        ("settings.show_bookmarks", PlaceGroup::Bookmarks),
        ("settings.show_servers", PlaceGroup::Servers),
        ("settings.show_devices", PlaceGroup::Devices),
        ("settings.show_network", PlaceGroup::Network),
        #[cfg(windows)]
        ("settings.show_wsl", PlaceGroup::Wsl),
    ];
    for (key, group) in groups {
        group_switch(ui, f.draft, key, group);
    }
}

fn group_switch(ui: &mut Ui, draft: &mut Settings, key: &'static str, group: PlaceGroup) {
    let mut shown = draft.sidebar_group_shown(group);
    let before = shown;
    switch(ui, key, &mut shown);
    if shown != before {
        draft.set_sidebar_group_shown(group, shown);
    }
}

fn font_rows(ui: &mut Ui, f: &mut Form) {
    let width = ui.spacing().combo_width;
    Row::new(t("settings.font_family")).show(ui, width, |ui, name| {
        font_combo(ui, name, &mut f.draft.font_family);
    });
}

fn size_rows(ui: &mut Ui, f: &mut Form) {
    font_size(ui, "settings.list_font_size", &mut f.draft.list_font_size);
    font_size(ui, "settings.tree_font_size", &mut f.draft.tree_font_size);
}

fn font_size(ui: &mut Ui, key: &'static str, size: &mut f32) {
    let slider = ValueSlider::new(size, MIN_FONT_SIZE..=MAX_FONT_SIZE, t(key));
    slider_row(ui, Row::new(t(key)), slider.format(|px| format!("{px} px")));
}

fn sorting_rows(ui: &mut Ui, f: &mut Form) {
    choose(
        ui,
        Row::new(t("settings.folder_order")),
        "folder-order",
        &mut f.draft.folder_order,
        &[FolderOrder::Top, FolderOrder::Mixed, FolderOrder::Bottom],
        folder_order_text,
    );
}

fn display_rows(ui: &mut Ui, f: &mut Form) {
    choose(
        ui,
        Row::new(t("settings.date_format")),
        "date-format",
        &mut f.draft.date_format,
        &[DateFormat::Locale, DateFormat::Iso],
        date_format_text,
    );
}

fn icon_view_rows(ui: &mut Ui, f: &mut Form) {
    choose(
        ui,
        Row::new(t("settings.default_view")),
        "default-view",
        &mut f.draft.default_view,
        &[ViewMode::Details, ViewMode::Icons],
        view_text,
    );
    icon_size(ui, &mut f.draft.icon_size);
    switch(ui, "settings.thumbnails", &mut f.draft.thumbnails);
    let row = Row::new(t("settings.thumbnails_on_network"))
        .sub()
        .enabled(f.draft.thumbnails);
    toggle_row(ui, row, &mut f.draft.thumbnails_on_network);
}

fn view_text(view: ViewMode) -> &'static str {
    match view {
        ViewMode::Details => t("view.details"),
        ViewMode::Icons => t("view.icons"),
    }
}

/// Dragging moves in steps of [`ICON_SIZE_STEP`].
fn icon_size(ui: &mut Ui, size: &mut u32) {
    let before = *size;
    let name = t("settings.icon_size");
    let slider = ValueSlider::new(size, MIN_ICON_SIZE..=MAX_ICON_SIZE, name);
    slider_row(ui, Row::new(name), slider);
    if *size != before {
        let steps = (*size - MIN_ICON_SIZE + ICON_SIZE_STEP / 2) / ICON_SIZE_STEP;
        *size = (MIN_ICON_SIZE + steps * ICON_SIZE_STEP).min(MAX_ICON_SIZE);
    }
}

fn preload_rows(ui: &mut Ui, f: &mut Form) {
    switch(ui, "settings.preload", &mut f.draft.preload_subfolders);
}

fn click_rows(ui: &mut Ui, f: &mut Form) {
    let tree = &mut f.draft.tree_single_click;
    switch(ui, "settings.tree_single_click", tree);
    let list = &mut f.draft.list_single_click;
    switch(ui, "settings.list_single_click", list);
}

fn drag_rows(ui: &mut Ui, f: &mut Form) {
    let row = Row::new(t("settings.drag_copy_modifier"));
    choose(
        ui,
        row.help(t("settings.drag_copy_modifier_note")),
        "drag-copy-modifier",
        &mut f.draft.drag_copy_modifier,
        &DragModifier::ALL,
        DragModifier::label,
    );
}

fn window_rows(ui: &mut Ui, f: &mut Form) {
    noted_switch(
        ui,
        "settings.single_instance",
        "settings.single_instance_note",
        &mut f.draft.single_instance,
    );
}

fn delete_rows(ui: &mut Ui, f: &mut Form) {
    switch(ui, "settings.use_trash", &mut f.draft.use_trash);
    switch(ui, "settings.confirm_delete", &mut f.draft.confirm_delete);
    if !f.draft.use_trash {
        warning(ui, t("settings.confirm_delete_note"));
    }
}

fn conflict_rows(ui: &mut Ui, f: &mut Form) {
    choose(
        ui,
        Row::new(t("settings.conflict_policy")),
        "conflict-policy",
        &mut f.draft.conflict_policy,
        &ConflictChoice::ALL,
        ConflictChoice::label,
    );
}

fn worker_rows(ui: &mut Ui, f: &mut Form) {
    let name = t("settings.copy_workers");
    let slider = ValueSlider::new(&mut f.draft.copy_workers, 0..=MAX_COPY_WORKERS, name);
    let row = Row::new(name).help(t("settings.copy_workers_note"));
    slider_row(ui, row, slider.format(workers_text));
}

fn workers_text(workers: f64) -> String {
    if workers == 0.0 {
        t("settings.copy_workers_auto").to_owned()
    } else {
        workers.to_string()
    }
}

fn safety_rows(ui: &mut Ui, f: &mut Form) {
    noted_switch(
        ui,
        "settings.verify_copies",
        "settings.verify_copies_note",
        &mut f.draft.verify_copies,
    );
}

fn search_rows(ui: &mut Ui, f: &mut Form) {
    let search = &mut f.draft.search;
    number(
        ui,
        Row::new(t("settings.search_result_cap")).help(t("settings.search_result_cap_note")),
        &mut search.result_cap,
        MIN_RESULT_CAP..=MAX_RESULT_CAP,
        "",
    );
    choose(
        ui,
        Row::new(t("settings.search_glob_scope")).help(t("settings.search_glob_scope_note")),
        "search-glob-scope",
        &mut search.glob_scope,
        &[GlobScopeChoice::Name, GlobScopeChoice::RelativePath],
        glob_scope_text,
    );
    let case = &mut search.case_sensitive;
    switch(ui, "settings.search_case_sensitive", case);
    switch(ui, "settings.search_warn_root", &mut search.warn_root);
}

fn server_rows(ui: &mut Ui, f: &mut Form) {
    server_tab_rows(ui, f.draft);
    server_connection_rows(ui, f.draft);
    server_transfer_rows(ui, f.draft);
    saved_servers_row(ui, f.manage_servers);
}

fn server_tab_rows(ui: &mut Ui, draft: &mut Settings) {
    let servers = &mut draft.servers;
    choose(
        ui,
        Row::new(t("settings.servers_tab_title")).help(t("settings.servers_tab_title_note")),
        "servers-tab-title",
        &mut servers.tab_title,
        &[TabTitle::ServerFolder, TabTitle::Folder, TabTitle::Server],
        tab_title_text,
    );
    choose(
        ui,
        Row::new(t("settings.servers_reopen")).help(t("settings.servers_reopen_note")),
        "servers-reopen",
        &mut servers.reopen,
        &[ReopenFolder::LastFolder, ReopenFolder::StartingFolder],
        reopen_text,
    );
    noted_switch(
        ui,
        "settings.servers_ssh_hosts",
        "settings.servers_ssh_hosts_note",
        &mut servers.show_ssh_config_hosts,
    );
    noted_switch(
        ui,
        "settings.servers_restore_tabs",
        "settings.servers_restore_tabs_note",
        &mut servers.restore_remote_tabs,
    );
}

fn server_connection_rows(ui: &mut Ui, draft: &mut Settings) {
    let servers = &mut draft.servers;
    number(
        ui,
        Row::new(t("settings.servers_connect_timeout")),
        &mut servers.connect_timeout_secs,
        1..=MAX_SECONDS,
        " s",
    );
    number(
        ui,
        Row::new(t("settings.servers_keepalive")).help(t("settings.servers_keepalive_note")),
        &mut servers.keepalive_secs,
        0..=MAX_SECONDS,
        " s",
    );
}

fn server_transfer_rows(ui: &mut Ui, draft: &mut Settings) {
    let servers = &mut draft.servers;
    let name = t("settings.servers_parallel");
    let range = 1..=MAX_PARALLEL_TRANSFERS;
    let slider = ValueSlider::new(&mut servers.parallel_transfers, range, name);
    let row = Row::new(name).help(t("settings.servers_parallel_note"));
    slider_row(ui, row, slider);
    noted_switch(
        ui,
        "settings.servers_thumbnails",
        "settings.servers_thumbnails_note",
        &mut servers.remote_thumbnails,
    );
    number(
        ui,
        Row::new(t("settings.servers_preview_limit"))
            .help(t("settings.servers_preview_limit_note")),
        &mut servers.remote_preview_limit_mb,
        1..=MAX_PREVIEW_LIMIT_MB,
        " MB",
    );
}

fn saved_servers_row(ui: &mut Ui, manage: &mut bool) {
    let button = Button::new(t("settings.servers_manage"));
    let width = button.width(ui);
    let row = Row::new(t("settings.servers_saved")).help(t("settings.servers_saved_note"));
    row.show(ui, width, |ui, _| {
        if ui.add(button).clicked() {
            *manage = true;
        }
    });
}

fn tab_title_text(title: TabTitle) -> &'static str {
    match title {
        TabTitle::ServerFolder => t("settings.servers_tab_title_server_folder"),
        TabTitle::Folder => t("settings.servers_tab_title_folder"),
        TabTitle::Server => t("settings.servers_tab_title_server"),
    }
}

fn reopen_text(reopen: ReopenFolder) -> &'static str {
    match reopen {
        ReopenFolder::LastFolder => t("settings.servers_reopen_last"),
        ReopenFolder::StartingFolder => t("settings.servers_reopen_starting"),
    }
}

fn glob_scope_text(scope: GlobScopeChoice) -> &'static str {
    match scope {
        GlobScopeChoice::Name => t("search.scope.name"),
        GlobScopeChoice::RelativePath => t("search.scope.relative_path"),
    }
}

fn folder_order_text(order: FolderOrder) -> &'static str {
    match order {
        FolderOrder::Top => t("folder_order.top"),
        FolderOrder::Mixed => t("folder_order.mixed"),
        FolderOrder::Bottom => t("folder_order.bottom"),
    }
}

fn date_format_text(format: DateFormat) -> &'static str {
    match format {
        DateFormat::Locale => t("date_format.locale"),
        DateFormat::Iso => t("date_format.iso"),
    }
}

/// Each language is listed under its own name, so it stays findable when the UI language is unreadable.
fn language_name(language: Language) -> &'static str {
    match language {
        Language::System => t("language.system"),
        other => other.native_name(),
    }
}

/// Creates the user theme folder if needed and opens it in the system file manager.
fn open_themes_dir() {
    let Some(dir) = Settings::themes_dir() else {
        return;
    };
    if let Err(err) = std::fs::create_dir_all(&dir).and_then(|()| open_with_system(&dir)) {
        log::warn!("cannot open {}: {err}", dir.display());
    }
}

/// The design system's list cannot filter, so this one keeps egui's popup with its chevron.
fn font_combo(ui: &mut Ui, name: Id, family: &mut Option<String>) {
    let filter_id = ui.scope_id().with("font-filter");
    let width = ui.spacing().combo_width.min(ui.available_width());
    controls::combo("font-family")
        .width(width)
        .truncate()
        .selected_text(family.as_deref().unwrap_or(t("settings.font_default")))
        .height(300.0)
        .show_ui(ui, |ui| font_list(ui, family, filter_id))
        .response
        .labelled_by(name);
}

/// The font combo's popup: a filter field and the matching system fonts.
fn font_list(ui: &mut Ui, family: &mut Option<String>, filter_id: egui::Id) {
    let mut filter: String = ui.data_mut(|d| d.get_temp(filter_id).unwrap_or_default());
    let edit = TextEdit::singleline(&mut filter).hint_text(t("settings.font_filter"));
    ui.add(controls::field(edit));
    let needle = filter.to_lowercase();
    ui.data_mut(|d| d.insert_temp(filter_id, filter));
    if needle.is_empty() {
        ui.selectable_value(family, None, t("settings.font_default"));
    }
    let names = theme::system_font_families();
    let matches: Vec<usize> = lowercase_families()
        .iter()
        .enumerate()
        .filter(|(_, lower)| lower.contains(&needle))
        .map(|(i, _)| i)
        .collect();
    let row_height = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().max_height(240.0).show_rows(
        ui,
        row_height,
        matches.len(),
        |ui, range| {
            for &i in &matches[range] {
                ui.selectable_value(family, Some(names[i].clone()), &names[i]);
            }
        },
    );
}

fn lowercase_families() -> &'static [String] {
    static LOWER: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    LOWER.get_or_init(|| {
        theme::system_font_families()
            .iter()
            .map(|name| name.to_lowercase())
            .collect()
    })
}
