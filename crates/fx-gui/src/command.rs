//! Named commands, their default shortcuts and the user keymap from `settings.toml`.
//!
//! `Command` is the parameterless, user-facing side of [`crate::action::Action`]: it has a stable id for
//! `[keymap]`, a title for the Keyboard page and default shortcuts. The resolved keymap is built when the
//! settings change, never per frame.

use eframe::egui::{Key, Modifiers};
use fx_app::{Caps, Explorer};
use std::collections::BTreeMap;
use std::sync::RwLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    AddTabToNewGroup,
    Refresh,
    Back,
    Forward,
    Up,
    ToggleBookmark,
    MoveDown,
    MoveUp,
    MoveLeft,
    MoveRight,
    OpenSelected,
    Search,
    CloseSearch,
    RevealSearchHit,
    Rename,
    Delete,
    DeletePermanent,
    SelectAll,
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
    UndoHistory,
    NewFolder,
    Properties,
    ExtractHere,
    ExtractToFolder,
    CompressZip,
    Compress,
    ViewDetails,
    ViewIcons,
    TogglePreview,
    NewWindow,
    OpenSettings,
    ConnectToServer,
    ManageServers,
    Palette,
    About,
    Exit,
}

pub struct Def {
    pub command: Command,
    /// Name in `[keymap]`.
    pub id: &'static str,
    /// Catalog key of the title.
    pub title: &'static str,
    /// Catalog key of the group heading on the Keyboard page.
    pub group: &'static str,
    pub defaults: &'static [&'static str],
    /// Fires with Ctrl or Alt held while a text field has focus. Plain keys never do.
    pub while_typing: bool,
}

const fn def(
    command: Command,
    id: &'static str,
    title: &'static str,
    group: &'static str,
    defaults: &'static [&'static str],
    while_typing: bool,
) -> Def {
    Def {
        command,
        id,
        title,
        group,
        defaults,
        while_typing,
    }
}

/// Ordered by group, so the Keyboard page can start a heading whenever the group changes.
pub const COMMANDS: &[Def] = &[
    def(
        Command::NewTab,
        "new_tab",
        "command.new_tab",
        "command_group.tabs",
        &["ctrl+t"],
        true,
    ),
    def(
        Command::CloseTab,
        "close_tab",
        "command.close_tab",
        "command_group.tabs",
        &["ctrl+w"],
        true,
    ),
    def(
        Command::NextTab,
        "next_tab",
        "command.next_tab",
        "command_group.tabs",
        &["ctrl+tab"],
        true,
    ),
    def(
        Command::PrevTab,
        "prev_tab",
        "command.prev_tab",
        "command_group.tabs",
        &["ctrl+shift+tab"],
        true,
    ),
    def(
        Command::AddTabToNewGroup,
        "add_tab_to_new_group",
        "command.add_tab_to_new_group",
        "command_group.tabs",
        &[],
        true,
    ),
    def(
        Command::Back,
        "back",
        "command.back",
        "command_group.navigation",
        &["alt+left", "backspace"],
        true,
    ),
    def(
        Command::Forward,
        "forward",
        "command.forward",
        "command_group.navigation",
        &["alt+right"],
        true,
    ),
    def(
        Command::Up,
        "up",
        "command.up",
        "command_group.navigation",
        &["alt+up"],
        true,
    ),
    def(
        Command::ToggleBookmark,
        "toggle_bookmark",
        "command.toggle_bookmark",
        "command_group.navigation",
        &["ctrl+d"],
        true,
    ),
    def(
        Command::Refresh,
        "refresh",
        "command.refresh",
        "command_group.navigation",
        &["f5"],
        true,
    ),
    def(
        Command::OpenSelected,
        "open_selected",
        "command.open_selected",
        "command_group.navigation",
        &["enter"],
        false,
    ),
    def(
        Command::Search,
        "search",
        "command.search",
        "command_group.navigation",
        &["ctrl+f", "ctrl+e"],
        true,
    ),
    def(
        Command::CloseSearch,
        "close_search",
        "command.close_search",
        "command_group.navigation",
        &["escape"],
        false,
    ),
    def(
        Command::RevealSearchHit,
        "reveal_search_hit",
        "command.reveal_search_hit",
        "command_group.navigation",
        &["ctrl+enter"],
        true,
    ),
    def(
        Command::MoveUp,
        "move_up",
        "command.move_up",
        "command_group.selection",
        &["up"],
        false,
    ),
    def(
        Command::MoveDown,
        "move_down",
        "command.move_down",
        "command_group.selection",
        &["down"],
        false,
    ),
    def(
        Command::MoveLeft,
        "move_left",
        "command.move_left",
        "command_group.selection",
        &["left"],
        false,
    ),
    def(
        Command::MoveRight,
        "move_right",
        "command.move_right",
        "command_group.selection",
        &["right"],
        false,
    ),
    def(
        Command::SelectAll,
        "select_all",
        "command.select_all",
        "command_group.selection",
        &["ctrl+a"],
        false,
    ),
    def(
        Command::Rename,
        "rename",
        "command.rename",
        "command_group.file_ops",
        &["f2"],
        false,
    ),
    def(
        Command::Delete,
        "delete",
        "command.delete",
        "command_group.file_ops",
        &["delete"],
        false,
    ),
    def(
        Command::DeletePermanent,
        "delete_permanent",
        "command.delete_permanent",
        "command_group.file_ops",
        &["shift+delete"],
        false,
    ),
    def(
        Command::NewFolder,
        "new_folder",
        "command.new_folder",
        "command_group.file_ops",
        &["ctrl+shift+n"],
        false,
    ),
    def(
        Command::Properties,
        "properties",
        "command.properties",
        "command_group.file_ops",
        &["alt+enter"],
        false,
    ),
    def(
        Command::ExtractHere,
        "extract_here",
        "command.extract_here",
        "command_group.file_ops",
        &[],
        false,
    ),
    def(
        Command::ExtractToFolder,
        "extract_to_folder",
        "command.extract_to_folder",
        "command_group.file_ops",
        &[],
        false,
    ),
    def(
        Command::CompressZip,
        "compress_zip",
        "command.compress_zip",
        "command_group.file_ops",
        &[],
        false,
    ),
    def(
        Command::Compress,
        "compress",
        "command.compress",
        "command_group.file_ops",
        &[],
        false,
    ),
    def(
        Command::Copy,
        "copy",
        "command.copy",
        "command_group.clipboard",
        &["ctrl+c"],
        false,
    ),
    def(
        Command::Cut,
        "cut",
        "command.cut",
        "command_group.clipboard",
        &["ctrl+x"],
        false,
    ),
    def(
        Command::Paste,
        "paste",
        "command.paste",
        "command_group.clipboard",
        &["ctrl+v"],
        false,
    ),
    def(
        Command::Undo,
        "undo",
        "command.undo",
        "command_group.edit",
        &["ctrl+z"],
        false,
    ),
    def(
        Command::Redo,
        "redo",
        "command.redo",
        "command_group.edit",
        &["ctrl+shift+z", "ctrl+y"],
        false,
    ),
    def(
        Command::UndoHistory,
        "undo_history",
        "command.undo_history",
        "command_group.edit",
        &[],
        false,
    ),
    def(
        Command::ViewDetails,
        "view_details",
        "command.view_details",
        "command_group.view",
        &["ctrl+1"],
        true,
    ),
    def(
        Command::ViewIcons,
        "view_icons",
        "command.view_icons",
        "command_group.view",
        &["ctrl+2"],
        true,
    ),
    def(
        Command::TogglePreview,
        "toggle_preview",
        "command.toggle_preview",
        "command_group.view",
        &["f11"],
        false,
    ),
    def(
        Command::NewWindow,
        "new_window",
        "command.new_window",
        "command_group.application",
        &["ctrl+n"],
        true,
    ),
    def(
        Command::OpenSettings,
        "open_settings",
        "command.open_settings",
        "command_group.application",
        &["ctrl+comma"],
        false,
    ),
    def(
        Command::ConnectToServer,
        "connect_to_server",
        "connect.command_title",
        "command_group.application",
        &["ctrl+shift+s"],
        true,
    ),
    def(
        Command::ManageServers,
        "manage_servers",
        "connect.manage_title",
        "command_group.application",
        &[],
        false,
    ),
    def(
        Command::Palette,
        "command_palette",
        "command.command_palette",
        "command_group.application",
        &["ctrl+shift+p"],
        true,
    ),
    def(
        Command::About,
        "about",
        "command.about",
        "command_group.application",
        &["f1"],
        false,
    ),
    // Unbound by default: Alt+F4 / Cmd+Q already close the window, and a stray Ctrl+Q would cancel running transfers.
    def(
        Command::Exit,
        "exit",
        "command.exit",
        "command_group.application",
        &[],
        false,
    ),
];

impl Command {
    pub fn def(self) -> &'static Def {
        COMMANDS
            .iter()
            .find(|d| d.command == self)
            .expect("every command has a definition")
    }
}

/// A key with its modifiers, e.g. Ctrl+Shift+N.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl Shortcut {
    /// Parses `ctrl+shift+n`: case-insensitive, `+`-separated, modifiers `ctrl`, `cmd` (macOS), `shift`, `alt`,
    /// key last.
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = Modifiers::NONE;
        let mut key = None;
        for part in text.split('+') {
            let part = part.trim().to_ascii_lowercase();
            match part.as_str() {
                "ctrl" => modifiers.ctrl = true,
                "cmd" => modifiers.mac_cmd = true,
                "shift" => modifiers.shift = true,
                "alt" => modifiers.alt = true,
                _ if key.is_none() => key = Some(key_from_name(&part)?),
                _ => return None,
            }
        }
        Some(Self {
            modifiers,
            key: key?,
        })
    }

    /// The canonical stored form, e.g. `ctrl+shift+n`.
    pub fn id(&self) -> String {
        self.text(|s| s.to_ascii_lowercase())
    }

    /// The form shown to the user, e.g. `Ctrl+Shift+N`.
    pub fn display(&self) -> String {
        self.text(str::to_owned)
    }

    fn text(&self, case: impl Fn(&str) -> String) -> String {
        let mut out = String::new();
        for (on, name) in [
            (self.modifiers.ctrl, "Ctrl"),
            (self.modifiers.mac_cmd, "Cmd"),
            (self.modifiers.shift, "Shift"),
            (self.modifiers.alt, "Alt"),
        ] {
            if on {
                out.push_str(&case(name));
                out.push('+');
            }
        }
        out + &case(&key_name(self.key))
    }

    fn weight(&self) -> u32 {
        u32::from(self.modifiers.ctrl)
            + u32::from(self.modifiers.mac_cmd)
            + u32::from(self.modifiers.shift)
            + u32::from(self.modifiers.alt)
    }
}

fn key_name(key: Key) -> String {
    match key {
        Key::Comma => "Comma".to_owned(),
        Key::Plus => "Plus".to_owned(),
        other => other.name().to_owned(),
    }
}

fn key_from_name(name: &str) -> Option<Key> {
    Key::ALL
        .iter()
        .copied()
        .find(|k| key_name(*k).eq_ignore_ascii_case(name))
}

/// A default shortcut as written for Windows and Linux, in the form of this platform. macOS uses Cmd where
/// they use Ctrl, except with Tab: Cmd+Tab belongs to the system's application switcher.
fn platform_default(shortcut: &str, mac: bool) -> String {
    if !mac || shortcut.ends_with("tab") {
        return shortcut.to_owned();
    }
    shortcut.replace("ctrl+", "cmd+")
}

impl Def {
    pub fn default_shortcuts(&self) -> Vec<String> {
        self.defaults
            .iter()
            .map(|s| platform_default(s, cfg!(target_os = "macos")))
            .collect()
    }
}

pub struct Binding {
    pub shortcut: Shortcut,
    pub command: Command,
}

#[derive(Default)]
pub struct Keymap {
    /// Most specific modifiers first, so Ctrl+Shift+N is tried before Ctrl+N.
    pub bindings: Vec<Binding>,
}

/// Shortcut strings of `command`: the override when present, else the defaults.
fn strings(command: Command, overrides: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let d = command.def();
    overrides
        .get(d.id)
        .cloned()
        .unwrap_or_else(|| d.default_shortcuts())
}

/// Defaults plus `overrides`. Unknown ids and unparsable shortcuts are skipped and returned as problems.
pub fn resolve(overrides: &BTreeMap<String, Vec<String>>) -> (Keymap, Vec<String>) {
    let mut problems = Vec::new();
    for (id, keys) in overrides {
        if !COMMANDS.iter().any(|d| d.id == id) {
            problems.push(id.clone());
            continue;
        }
        for k in keys.iter().filter(|k| Shortcut::parse(k).is_none()) {
            problems.push(format!("{id} = {k}"));
        }
    }
    let mut bindings: Vec<Binding> = COMMANDS
        .iter()
        .flat_map(|d| {
            strings(d.command, overrides)
                .into_iter()
                .filter_map(|s| Shortcut::parse(&s))
                .map(|shortcut| Binding {
                    shortcut,
                    command: d.command,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    bindings.sort_by_key(|b| std::cmp::Reverse(b.shortcut.weight()));
    (Keymap { bindings }, problems)
}

/// Shortcuts of `command` under `overrides`, parsed.
pub fn shortcuts(command: Command, overrides: &BTreeMap<String, Vec<String>>) -> Vec<Shortcut> {
    strings(command, overrides)
        .iter()
        .filter_map(|s| Shortcut::parse(s))
        .collect()
}

/// Commands that act on the folder listing, which a search result list replaces.
pub fn needs_folder_listing(command: Command) -> bool {
    matches!(
        command,
        Command::Rename
            | Command::Delete
            | Command::DeletePermanent
            | Command::SelectAll
            | Command::Copy
            | Command::Cut
            | Command::Paste
            | Command::NewFolder
            | Command::Properties
            | Command::ExtractHere
            | Command::ExtractToFolder
            | Command::CompressZip
            | Command::Compress
    )
}

/// Commands that would change an archive or need a real file; archives are browsed read-only.
pub fn blocked_in_archive(command: Command) -> bool {
    matches!(
        command,
        Command::Rename
            | Command::Delete
            | Command::DeletePermanent
            | Command::Cut
            | Command::Paste
            | Command::NewFolder
            | Command::Properties
            | Command::Search
            | Command::CompressZip
            | Command::Compress
    )
}

/// Commands that open a dialog or panel before the explorer could refuse them.
pub fn opens_ui(command: Command) -> bool {
    matches!(
        command,
        Command::Rename
            | Command::Delete
            | Command::DeletePermanent
            | Command::NewFolder
            | Command::Search
    )
}

/// Commands the active file system cannot do, per its [`Caps`]; they stay disabled instead of failing late.
pub fn blocked_by_caps(command: Command, caps: Caps) -> bool {
    match command {
        Command::Rename => !(caps.writable && caps.rename),
        Command::Delete
        | Command::DeletePermanent
        | Command::Cut
        | Command::Paste
        | Command::NewFolder
        | Command::CompressZip
        | Command::Compress => !caps.writable,
        // The search walks this machine's disk.
        Command::Search => !caps.open_with,
        // Properties reads local metadata and permissions, so it needs the entries on this machine.
        Command::Properties => !caps.open_with,
        _ => false,
    }
}

/// Whether `command` applies to the active tab now. Inapplicable commands are shown disabled.
pub fn enabled(command: Command, explorer: &Explorer) -> bool {
    let tab = explorer.active();
    let selected = tab.selection_len();
    let search = explorer.search();
    if search.is_some() && needs_folder_listing(command) {
        return false;
    }
    if explorer.active_archive().is_some() && blocked_in_archive(command) {
        return false;
    }
    if blocked_by_caps(command, explorer.active_caps()) {
        return false;
    }
    match command {
        Command::RevealSearchHit => search.is_some_and(|s| s.selected().is_some()),
        Command::OpenSelected if search.is_some() => search.is_some_and(|s| s.selected().is_some()),
        Command::NextTab | Command::PrevTab | Command::CloseTab => explorer.tabs().len() > 1,
        Command::Back => tab.can_back(),
        Command::Forward => tab.can_forward(),
        Command::Up => tab.can_up(),
        Command::OpenSelected => tab.selected().is_some(),
        Command::Delete
        | Command::DeletePermanent
        | Command::Copy
        | Command::Cut
        | Command::Properties
        | Command::Rename
        | Command::CompressZip
        | Command::Compress => selected > 0,
        Command::ExtractHere | Command::ExtractToFolder => can_extract(explorer),
        Command::Paste => explorer.can_paste(),
        Command::Undo => explorer.can_undo(),
        Command::Redo => explorer.can_redo(),
        Command::MoveLeft | Command::MoveRight => tab.view_mode() == fx_app::ViewMode::Icons,
        _ => true,
    }
}

/// Inside an archive there is always something to extract; elsewhere an archive must be selected.
fn can_extract(explorer: &Explorer) -> bool {
    explorer.active_archive().is_some()
        || explorer
            .active()
            .selection()
            .into_iter()
            .any(|row| explorer.is_archive_row(row))
}

/// Other commands that share a shortcut with `command`.
pub fn conflicts(command: Command, overrides: &BTreeMap<String, Vec<String>>) -> Vec<Command> {
    let mine = shortcuts(command, overrides);
    COMMANDS
        .iter()
        .map(|d| d.command)
        .filter(|c| *c != command)
        .filter(|c| shortcuts(*c, overrides).iter().any(|s| mine.contains(s)))
        .collect()
}

/// The keymap the views read shortcut hints from; the app installs it when settings change.
static HINTS: RwLock<Vec<(Command, String)>> = RwLock::new(Vec::new());

pub fn install_hints(overrides: &BTreeMap<String, Vec<String>>) {
    let hints = COMMANDS
        .iter()
        .filter_map(|d| {
            shortcuts(d.command, overrides)
                .first()
                .map(|s| (d.command, s.display()))
        })
        .collect();
    *HINTS.write().unwrap_or_else(|e| e.into_inner()) = hints;
}

/// First shortcut of `command` for menus and tooltips; empty when unbound.
pub fn hint(command: Command) -> String {
    HINTS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(c, _)| *c == command)
        .map(|(_, s)| s.clone())
        .unwrap_or_default()
}

/// A tooltip text with the live shortcut appended, e.g. `Rename (F2)`.
pub fn tip(key: &'static str, command: Command) -> String {
    let (text, hint) = (fx_app::t(key), hint(command));
    if hint.is_empty() {
        text.to_owned()
    } else {
        format!("{text} ({hint})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(entries: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
        entries
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.iter().map(|s| (*s).to_owned()).collect()))
            .collect()
    }

    #[test]
    fn macos_defaults_use_cmd_except_for_tab() {
        assert_eq!(platform_default("ctrl+shift+n", true), "cmd+shift+n");
        assert_eq!(platform_default("ctrl+shift+tab", true), "ctrl+shift+tab");
        assert_eq!(platform_default("alt+left", true), "alt+left");
        assert_eq!(platform_default("ctrl+c", false), "ctrl+c");
    }

    #[test]
    fn a_cmd_shortcut_needs_the_command_key() {
        let s = Shortcut::parse("cmd+c").unwrap();
        assert_eq!((s.id(), s.display()), ("cmd+c".into(), "Cmd+C".into()));
        let cmd = Modifiers::MAC_CMD | Modifiers::COMMAND;
        assert!(cmd.matches_logically(s.modifiers));
        assert!(!Modifiers::CTRL.matches_logically(s.modifiers));
        assert!(!cmd.matches_logically(Shortcut::parse("ctrl+c").unwrap().modifiers));
    }

    #[test]
    fn parse_and_format_round_trip() {
        for text in [
            "ctrl+shift+n",
            "f2",
            "alt+left",
            "ctrl+comma",
            "shift+delete",
            "ctrl+tab",
        ] {
            let s = Shortcut::parse(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(s.id(), text);
        }
        assert_eq!(
            Shortcut::parse("Ctrl+Shift+N").unwrap().display(),
            "Ctrl+Shift+N"
        );
        assert_eq!(Shortcut::parse("ctrl+,").map(|s| s.key), None);
        assert!(Shortcut::parse("ctrl+").is_none());
        assert!(Shortcut::parse("nope").is_none());
        assert!(Shortcut::parse("a+b").is_none());
    }

    #[test]
    fn defaults_reproduce_the_hard_wired_bindings() {
        let (keymap, problems) = resolve(&BTreeMap::new());
        assert!(problems.is_empty());
        let expected = [
            ("ctrl+t", Command::NewTab),
            ("ctrl+w", Command::CloseTab),
            ("ctrl+tab", Command::NextTab),
            ("ctrl+shift+tab", Command::PrevTab),
            ("f5", Command::Refresh),
            ("alt+left", Command::Back),
            ("backspace", Command::Back),
            ("alt+right", Command::Forward),
            ("alt+up", Command::Up),
            ("down", Command::MoveDown),
            ("up", Command::MoveUp),
            ("left", Command::MoveLeft),
            ("right", Command::MoveRight),
            ("ctrl+1", Command::ViewDetails),
            ("ctrl+2", Command::ViewIcons),
            ("enter", Command::OpenSelected),
            ("f2", Command::Rename),
            ("delete", Command::Delete),
            ("shift+delete", Command::DeletePermanent),
            ("ctrl+a", Command::SelectAll),
            ("ctrl+c", Command::Copy),
            ("ctrl+x", Command::Cut),
            ("ctrl+v", Command::Paste),
            ("ctrl+z", Command::Undo),
            ("ctrl+shift+z", Command::Redo),
            ("ctrl+y", Command::Redo),
            ("ctrl+shift+n", Command::NewFolder),
            ("alt+enter", Command::Properties),
            ("ctrl+comma", Command::OpenSettings),
            ("ctrl+f", Command::Search),
            ("ctrl+e", Command::Search),
            ("escape", Command::CloseSearch),
            ("ctrl+enter", Command::RevealSearchHit),
            ("f1", Command::About),
            ("f11", Command::TogglePreview),
            ("ctrl+d", Command::ToggleBookmark),
            ("ctrl+shift+p", Command::Palette),
            ("ctrl+shift+s", Command::ConnectToServer),
        ];
        for (text, command) in expected {
            let text = platform_default(text, cfg!(target_os = "macos"));
            let s = Shortcut::parse(&text).unwrap();
            assert!(
                keymap
                    .bindings
                    .iter()
                    .any(|b| b.shortcut == s && b.command == command),
                "{text} -> {command:?}"
            );
        }
        assert_eq!(keymap.bindings.len(), 39);
    }

    #[test]
    fn redo_has_two_defaults_and_undo_can_be_rebound() {
        let defaults = BTreeMap::new();
        let ids = |c| {
            shortcuts(c, &defaults)
                .iter()
                .map(Shortcut::id)
                .collect::<Vec<_>>()
        };
        let native = |text: &str| platform_default(text, cfg!(target_os = "macos"));
        assert_eq!(ids(Command::Undo), [native("ctrl+z")]);
        assert_eq!(
            ids(Command::Redo),
            [native("ctrl+shift+z"), native("ctrl+y")]
        );
        assert!(ids(Command::UndoHistory).is_empty());
        let o = map(&[("undo", &["alt+z"])]);
        let (keymap, problems) = resolve(&o);
        assert!(problems.is_empty());
        let undo: Vec<_> = keymap
            .bindings
            .iter()
            .filter(|b| b.command == Command::Undo)
            .collect();
        assert_eq!(undo.len(), 1);
        assert_eq!(undo[0].shortcut.id(), "alt+z");
    }

    #[test]
    fn a_connection_that_is_not_live_blocks_everything_that_changes_or_reads_the_tree() {
        for command in [
            Command::Rename,
            Command::Delete,
            Command::DeletePermanent,
            Command::Cut,
            Command::Paste,
            Command::NewFolder,
            Command::CompressZip,
            Command::Compress,
            Command::Search,
            Command::Properties,
        ] {
            assert!(blocked_by_caps(command, Caps::NONE), "{command:?}");
            assert!(!blocked_by_caps(command, Caps::LOCAL), "{command:?}");
        }
    }

    #[test]
    fn navigation_and_copy_are_never_blocked_by_caps() {
        for command in [Command::Copy, Command::Refresh, Command::Back, Command::Up] {
            assert!(!blocked_by_caps(command, Caps::NONE), "{command:?}");
        }
    }

    #[test]
    fn rename_needs_an_in_place_rename_on_a_writable_server() {
        let writable = Caps {
            writable: true,
            ..Caps::NONE
        };
        assert!(blocked_by_caps(Command::Rename, writable));
        let renaming = Caps {
            rename: true,
            ..writable
        };
        assert!(!blocked_by_caps(Command::Rename, renaming));
        assert!(!blocked_by_caps(Command::Delete, writable));
    }

    #[test]
    fn a_writable_server_without_local_bytes_still_blocks_search_and_properties() {
        let server = Caps {
            writable: true,
            rename: true,
            ..Caps::NONE
        };
        assert!(blocked_by_caps(Command::Search, server));
        assert!(blocked_by_caps(Command::Properties, server));
        assert!(!blocked_by_caps(Command::Paste, server));
    }

    #[test]
    fn overrides_rebind_add_and_unbind() {
        let o = map(&[("rename", &["f3", "ctrl+r"]), ("about", &[])]);
        let (keymap, problems) = resolve(&o);
        assert!(problems.is_empty());
        let keys = |c| {
            shortcuts(c, &o)
                .iter()
                .map(Shortcut::id)
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(Command::Rename), ["f3", "ctrl+r"]);
        assert!(keys(Command::About).is_empty());
        assert!(!keymap.bindings.iter().any(|b| b.command == Command::About));
    }

    #[test]
    fn bad_entries_are_reported_and_skipped() {
        let o = map(&[("nonsense", &["f9"]), ("copy", &["ctrl+c", "ctrl+bogus"])]);
        let (keymap, problems) = resolve(&o);
        assert_eq!(problems, ["copy = ctrl+bogus", "nonsense"]);
        assert!(keymap.bindings.iter().any(|b| b.command == Command::Copy));
    }

    #[test]
    fn specific_modifiers_come_first_and_conflicts_are_found() {
        let (keymap, _) = resolve(&BTreeMap::new());
        let weights: Vec<u32> = keymap
            .bindings
            .iter()
            .map(|b| b.shortcut.weight())
            .collect();
        assert!(weights.windows(2).all(|w| w[0] >= w[1]));
        let copy = Command::Copy.def().default_shortcuts();
        let o = BTreeMap::from([("rename".to_owned(), copy)]);
        assert_eq!(conflicts(Command::Rename, &o), [Command::Copy]);
        assert_eq!(conflicts(Command::Copy, &o), [Command::Rename]);
        assert!(conflicts(Command::Paste, &BTreeMap::new()).is_empty());
    }

    #[test]
    fn every_unknown_command_of_a_large_keymap_is_reported() {
        let o: BTreeMap<_, _> = (0..100)
            .map(|i| (format!("x{i}"), vec!["f9".to_owned()]))
            .collect();
        let (_, problems) = resolve(&o);
        assert_eq!(problems.len(), 100);
    }

    #[test]
    fn changing_commands_are_disabled_inside_an_archive() {
        let (mut explorer, dir) = crate::test_support::archive_explorer("commands");
        assert!(enabled(Command::NewFolder, &explorer));
        explorer.navigate(dir.join("alpha.zip"));
        crate::test_support::wait_for(&mut explorer, |e| e.active_archive().is_some());
        explorer.active_mut().select_all();
        assert!(enabled(Command::ExtractHere, &explorer));
        for command in [
            Command::NewFolder,
            Command::Delete,
            Command::Cut,
            Command::CompressZip,
        ] {
            assert!(!enabled(command, &explorer), "{command:?}");
        }
        assert!(enabled(Command::Copy, &explorer));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn folder_listing_commands_are_disabled_while_a_search_shows() {
        let explorer = crate::test_support::searching_explorer();
        for command in [Command::Delete, Command::Copy, Command::Rename] {
            assert!(needs_folder_listing(command));
            assert!(!enabled(command, &explorer), "{command:?}");
        }
    }
}
