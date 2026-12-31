//! fx-core: fast directory listing, copying and archives. No CLI knowledge.

mod archive;
mod cloud;
mod copy;
mod devices;
mod fs;
mod list;
mod listing;
mod location;
mod location_error;
pub mod meta;
mod pool;
pub mod portable;
mod programs;
mod remote_path;
mod search;
mod sort;
mod space;
mod storage;
mod sys;
pub mod tags;
mod url_escape;
mod volume;
mod walk;
mod watch;

pub use archive::{
    CreateRequest, ExtractRequest, Format as ArchiveFormat, Level, Limits as ArchiveLimits,
    compress, extract, split as split_archive_path,
};
pub use cloud::{CloudPin, CloudStatus, pinned_attributes, status_from_attributes};
pub use copy::{
    CompletedItem, Completion, Conflict, ConflictPolicy, CopyError, CopyPlan, Durability, Endpoint,
    ErrorOp, Item, Method, Op, Order, Os, Overrides, RemoteItem, RemoteRequest, Request,
    Resolution, RunState, Schedule, Snapshot, Summary, Transfer, TransferHandle, keep_both_name,
    rename_no_replace,
};
pub use devices::{
    Device, DeviceAction, DeviceError, DeviceKind, ShareError, discover as discover_devices,
    discover_portable as discover_portable_devices, normalize_share, run as run_device_action,
};
#[cfg(windows)]
pub use devices::{NetworkFolder, connect_network_folder, free_drive_letters};
pub use fs::{
    ByteRange, Caps, FileSystem, FsError, FsResult, FsWriter, LocalFs, RemoveMode, Stat,
    move_no_replace,
};
pub use list::{Backend, ListError, ListOptions, Listed, list_dir};
pub use listing::{Entry, EntryKind, Listing, creation_time};
pub use location::{Location, LocationError, ProviderKind, RemoteLocation, ServerId};
pub use programs::system_program;
pub use remote_path::RemotePath;
pub use search::{
    GlobScope, Hit, SearchEvent, SearchOptions, SearchQuery, UnreadableFolder, glob_matches, search,
};
pub use sort::natural_cmp;
pub use space::{SpaceInfo, is_probe_eligible, probe_free_space};
pub use storage::{REMOTE_DEFAULT_PARALLELISM, StorageKind, Strategy};
#[cfg(windows)]
pub use sys::network_share;
pub use sys::set_pin as set_cloud_pin;
pub use sys::volume_info;
pub use volume::{FAT32_MAX_FILE_SIZE, FsCaps, FsKind, VolumeId, VolumeInfo};
pub use walk::{WalkControl, WalkOptions, WalkStats, WalkVisitor, Walked, walk, walk_cancellable};
pub use watch::DirWatcher;
