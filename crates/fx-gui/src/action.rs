//! User intents raised by views (command bar, context menus, shortcuts) and executed by `App`.

use fx_app::{Density, SortSpec, ViewMode};

/// The pane that receives typed characters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pane {
    #[default]
    Listing,
    Tree,
}

pub enum Action {
    /// The user clicked in this pane.
    FocusPane(Pane),
    NewFolder,
    Rename,
    Delete {
        permanent: bool,
    },
    /// Delete these paths (not rows), e.g. folders picked in the tree.
    DeletePaths(Vec<std::path::PathBuf>),
    /// Rename the folder at this path, e.g. one picked in the tree.
    RenamePath(std::path::PathBuf),
    SelectAll,
    /// Keep the selected cloud files on this device, or give their space back.
    CloudPin(fx_core::CloudPin),
    Properties,
    /// Show the properties of these paths (not rows), e.g. a folder picked in the tree.
    PropertiesOf(Vec<std::path::PathBuf>),
    /// Ask how to compress the folder at this path, e.g. one picked in the tree.
    CompressPath(std::path::PathBuf),
    NewWindow,
    /// Put the active tab into a new group.
    NewTabGroup,
    /// Move this tab group into a window of its own.
    MoveGroupToNewWindow(u64),
    /// Move this tab into a window of its own.
    MoveTabToNewWindow(u64),
    OpenSettings,
    /// Ask which server to connect to, or to set up a new one.
    ConnectToServer,
    /// List the saved servers to edit, remove and reorder.
    ManageServers,
    /// An entry of a server menu; the dialogs it may need are opened by the app.
    ServerMenu(fx_app::ServerId, fx_app::ServerAction),
    OpenCommandPalette,
    OpenAbout,
    Exit,
    /// Ask for a new label for the bookmark at this index.
    RenameBookmark(usize),
    Refresh,
    /// A custom context menu entry, by its index in `Explorer::menu_entries`.
    RunMenuEntry {
        index: usize,
        selection: fx_app::Selection,
    },
    /// Row of the active tab.
    Open(usize),
    OpenInNewTab(usize),
    /// Let the user pick the app for the file at this row of the active tab.
    OpenWith(usize),
    /// Hand the file at this row of the active tab to the system, also when it is an archive.
    OpenInSystem(usize),
    /// Extract the selection, or with `whole` the entire archive being browsed.
    Extract {
        to_folder: bool,
        whole: bool,
    },
    /// Compress the selection into a zip file named after it.
    CompressZip,
    /// Ask how to compress the selection.
    Compress,
    /// Ask for a network folder to connect (Windows).
    #[cfg(windows)]
    ConnectNetworkFolder,
    CopyPath,
    Copy,
    Cut,
    /// Paste into the active folder.
    Paste,
    Undo,
    Redo,
    OpenUndoHistory,
    /// Paste into the folder at this row of the active tab.
    PasteInto(usize),
    /// Bookmarks the folder at this row, or removes its bookmark.
    ToggleBookmark(usize),
    Search(crate::views::search::SearchAction),
    SetSort(SortSpec),
    SetShowHidden(bool),
    /// Show or hide the preview pane.
    TogglePreview,
    SetDensity(Density),
    SetIconSize(u32),
    SetViewMode(ViewMode),
}
