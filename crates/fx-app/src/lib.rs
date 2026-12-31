//! fx-app: UI-agnostic view-model for a tabbed file explorer. No UI dependencies.

pub mod bulk_rename;
mod clipboard;
mod columns;
mod context_menu;
mod explorer;
mod format;
mod free_space;
pub mod i18n;
mod instance;
mod jobs;
mod launch;
mod location;
pub mod logging;
mod ops;
mod path_input;
mod place_group;
mod places;
pub mod preview;
mod probe;
mod properties;
mod recycle;
mod remote_ops;
mod remote_paths;
mod rename_order;
mod search;
mod servers;
mod settings;
mod state;
mod tab;
mod tab_groups;
mod temp;
mod thumbnails;
mod transfers;
mod tree;
mod type_ahead;
mod undo;
mod view;
#[cfg(windows)]
mod wsl;

pub use clipboard::{ClipboardFiles, SystemClipboard};
pub use columns::{ListColumn, cloud_status_label};
pub use context_menu::{
    Count, DEFAULT_MENU_ICON, EntryForm, Invocation, Kind as MenuKind, LoadedEntry, MENU_ICONS,
    MenuEditor, MenuEntry, MenuMatch, MenuNode, Os as MenuOs, Problem as MenuProblem, Selection,
    StoredEntry, Warning as MenuWarning, entries_for, expand,
};
pub use explorer::ServerFollowUp;
pub use explorer::{
    Explorer, REVALIDATE_INTERVAL, SearchStart, TestResult, WindowId, open_with_system,
};
pub use format::{
    AgeBucket, age, extension, format_elapsed, format_millis, format_number, format_size,
    format_time, format_time_seconds, set_date_format, stem_chars,
};
pub use fx_core::SpaceInfo;
pub use fx_core::meta::{Right, Sid};
pub use fx_core::{ArchiveFormat, Level};
pub use fx_core::{Caps, ProviderKind, RemotePath, ServerId};
pub use fx_remote::{
    FtpSecurity, Pasted, S3Preset, Secrets, ServerConfig, ServerDraft, ServerProfile, WebDavPreset,
    ftp_default_port, nextcloud_webdav_address, s3_endpoint,
};
pub use fx_thumbs::Thumb;
pub use i18n::{Language, t, tn, tr};
pub use instance::{
    Primary, Request as InstanceRequest, Role as InstanceRole, start as start_instance,
};
pub use launch::{Launch, UnknownOption};
pub use location::{archive_file_name, archive_folder_name};
pub use ops::{NameError, Notice, NoticeKind, display_name, validate_name};
pub use path_input::{PathSuggestions, SuggestionCaption, SuggestionRow};
pub use place_group::PlaceGroup;
pub use places::{Place, bookmark_places, breadcrumbs, relabel_places};
pub use properties::{
    AccountRow, Check, Field, Item, Press, Properties, RightBox, Switch, Tab as PropertiesTab,
    TabKind, Tri,
};
pub use remote_paths::{entry_path, is_remote_path};
pub use search::{SearchStatus, SearchView};
pub use servers::{
    BannerInput, ConnectionBanner, Crumb, DisconnectImpact, Liveness, MachineChip,
    RemoteDeletePrompt, ServerAction, ServerEntry, ServerMenuContext, ServerMenuEntry, ServerRoot,
    TerminalOs, TransferImpact, connection_banner, disconnect_impact, format_age, on_path,
    profile_identity, provider_label, remote_breadcrumbs, remote_delete_prompt, server_entries,
    server_menu, status_text, terminal_launch,
};
pub use servers::{
    ConnectRow, ConnectRowKind, ConnectTarget, ConnectionState, Dialer, RECENT_SERVERS_MAX,
    RecentServer, ServerBook, parse_ssh_config_hosts,
};
pub use servers::{
    DraftError, DraftWarning, DriveSignIn, FormDraft, FormKind, S3Fields, ServerIcon, SignInResult,
    color_from_name, color_name, s3_fields,
};
pub use settings::{
    ArchiveSettings, BulkRenameSettings, ConflictChoice, DEFAULT_THEME, DateFormat, Density,
    DragModifier, FolderOrder, GlobScopeChoice, MAX_FONT_SIZE, MAX_ICON_SIZE, MIN_FONT_SIZE,
    MIN_ICON_SIZE, MIN_RESULT_CAP, Preset, ReopenFolder, SearchSettings, ServerSettings, Settings,
    TabTitle, ViewMode, start_dir,
};
pub use state::{Bookmark, GroupState, State, WindowState};
pub use tab::{LoadState, Tab};
pub use tab_groups::{GroupColor, SavedGroup, TabGroup};
pub use temp::sweep_open_temp_dirs;
pub use thumbnails::ThumbKey;
pub use transfers::{TransferInfo, TransferState};
pub use tree::{Children, FolderTree, TreeNode};
pub use undo::{HistoryRow, UndoHistoryView};
pub use view::{DirView, SortColumn, SortSpec};
