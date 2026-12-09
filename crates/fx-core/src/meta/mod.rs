//! What one entry is, beyond what a listing shows: permissions, volume, attributes and folder totals.
//! Nothing here follows a final symlink or needs more rights than the user has.

mod acl;
mod change;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod chmod;
mod dacl;
mod filetype;
mod macmeta;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod macos_acl;
mod measure;
mod mode;
mod mounts;
mod plist;
pub mod share;
mod streams;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix;
mod winapply;
#[cfg(windows)]
mod windows;
mod winmeta;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod xattrs;

pub use acl::{AclRow, AclWho, RawAcl, parse_macos_acl, parse_posix_acl};
pub use change::{
    ApplyReport, Identity, ModeChange, PERMISSION_BITS, PermissionChange, TooDeep, parse_octal,
};
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use chmod::apply_permissions;
pub use dacl::{Ace, Dacl, DaclEdit, Granted, Right, Sid, plan};
pub use filetype::{Globs, XdgDirs};
pub use macmeta::{
    FLAG_HIDDEN, FLAG_LOCKED, FlagStore, MacMeta, MacVolume, QUARANTINE, Quarantine,
    apply_flags_with, volume_name,
};
pub use measure::{Failure, Tally, measure};
pub use mode::{octal, symbolic};
pub use mounts::{Mount, mount_for, parse_mountinfo};
pub use streams::{Stream, ZONE_STREAM, stream_name, unblock, zone_id};
pub use winapply::{WindowsChange, WindowsStore, apply_windows_with};
pub use winmeta::{
    ATTRIBUTE_ARCHIVE, ATTRIBUTE_HIDDEN, ATTRIBUTE_NOT_INDEXED, ATTRIBUTE_READONLY,
    ATTRIBUTE_SYSTEM, Account, Security, VersionInfo, WinMeta, WinVolume,
};

use crate::listing::{EntryKind, creation_time};
use crate::volume::FsKind;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryMeta {
    pub kind: EntryKind,
    /// Length of the entry itself; folders need [`measure`] for their content.
    pub len: u64,
    /// Allocated bytes; `None` where the platform does not report them cheaply.
    pub size_on_disk: Option<u64>,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub link_target: Option<PathBuf>,
    pub unix: Option<UnixMeta>,
    pub volume: Volume,
    /// User extended attributes (Linux); on macOS those that `mac` does not decode.
    pub xattrs: Vec<Xattr>,
    /// Entries of the access control list beyond the permission bits (Linux, macOS).
    pub acl: Vec<AclRow>,
    pub selinux: Option<String>,
    pub windows: Option<WinMeta>,
    pub mac: Option<MacMeta>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnixMeta {
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub owner: Option<String>,
    pub group: Option<String>,
    pub inode: u64,
    pub links: u64,
    pub block_size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    /// Filesystem type as the system names it.
    pub fs: Option<String>,
    pub space: Option<Space>,
    /// Linux only.
    pub mount: Option<Mount>,
    /// False for filesystems whose permission bits come from the mount options.
    pub stores_permissions: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    pub free: u64,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Xattr {
    pub name: String,
    pub value: Vec<u8>,
}

/// Reads everything about `path`; a symlink is described, not its target.
/// Only the basic stat can fail; whatever else the system will not tell stays empty.
pub fn read(path: &Path) -> io::Result<EntryMeta> {
    let meta = fs::symlink_metadata(path)?;
    let kind = kind_of(&meta);
    let mut entry = EntryMeta {
        kind,
        len: meta.len(),
        size_on_disk: size_on_disk(path, &meta),
        modified: meta.modified().ok(),
        created: creation_time(&meta),
        accessed: meta.accessed().ok(),
        link_target: (kind == EntryKind::Symlink)
            .then(|| fs::read_link(path).ok())
            .flatten(),
        unix: None,
        volume: volume(path, kind),
        xattrs: Vec::new(),
        acl: Vec::new(),
        selinux: None,
        windows: None,
        mac: None,
    };
    add_platform(path, &meta, &mut entry);
    Ok(entry)
}

fn kind_of(meta: &Metadata) -> EntryKind {
    let file_type = meta.file_type();
    if file_type.is_symlink() {
        EntryKind::Symlink
    } else if file_type.is_dir() {
        EntryKind::Dir
    } else if file_type.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    }
}

/// The folder whose volume holds `path`: a link's target may live elsewhere.
fn volume_dir(path: &Path, kind: EntryKind) -> &Path {
    if kind == EntryKind::Dir {
        return path;
    }
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

#[cfg(unix)]
fn size_on_disk(_path: &Path, meta: &Metadata) -> Option<u64> {
    // POSIX counts `st_blocks` in 512 byte units whatever the block size is.
    Some(std::os::unix::fs::MetadataExt::blocks(meta) * 512)
}

#[cfg(windows)]
fn size_on_disk(path: &Path, _meta: &Metadata) -> Option<u64> {
    windows::allocated(path)
}

#[cfg(not(any(unix, windows)))]
fn size_on_disk(_path: &Path, _meta: &Metadata) -> Option<u64> {
    None
}

fn volume(path: &Path, kind: EntryKind) -> Volume {
    let dir = volume_dir(path, kind);
    let info = crate::sys::volume_info(dir);
    let mount = current_mount(dir);
    let fs = fs_name(mount.as_ref(), info.fs);
    Volume {
        fs,
        space: space(dir),
        stores_permissions: mount
            .as_ref()
            .map_or(info.caps.posix_perms, Mount::stores_permissions),
        mount,
    }
}

/// The mount table names the type exactly; elsewhere only the known kinds have a name.
fn fs_name(mount: Option<&Mount>, kind: FsKind) -> Option<String> {
    match mount {
        Some(mount) => Some(mount.fs_type.clone()),
        None => (kind != FsKind::Other).then(|| kind.to_string()),
    }
}

#[cfg(target_os = "linux")]
fn current_mount(dir: &Path) -> Option<Mount> {
    let text = fs::read_to_string("/proc/self/mountinfo").ok()?;
    let dir = fs::canonicalize(dir).ok()?;
    mount_for(&parse_mountinfo(&text), &dir).cloned()
}

#[cfg(not(target_os = "linux"))]
fn current_mount(_dir: &Path) -> Option<Mount> {
    None
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn space(dir: &Path) -> Option<Space> {
    unix::space(dir)
}

#[cfg(windows)]
fn space(dir: &Path) -> Option<Space> {
    windows::space(dir)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn space(_dir: &Path) -> Option<Space> {
    None
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn add_platform(path: &Path, meta: &Metadata, entry: &mut EntryMeta) {
    entry.unix = Some(unix::describe(meta));
    add_attributes(path, entry);
    add_mac(path, meta, entry);
}

#[cfg(windows)]
fn add_platform(path: &Path, _meta: &Metadata, entry: &mut EntryMeta) {
    entry.windows = Some(windows::describe(path, entry.kind));
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn add_platform(_path: &Path, _meta: &Metadata, _entry: &mut EntryMeta) {}

#[cfg(target_os = "linux")]
fn add_attributes(path: &Path, entry: &mut EntryMeta) {
    entry.xattrs = xattrs::user(path);
    entry.selinux = xattrs::selinux(path);
    entry.acl = xattrs::acl(path)
        .into_iter()
        .map(|raw| raw.row(unix::user_name, unix::group_name))
        .collect();
}

#[cfg(target_os = "macos")]
fn add_attributes(path: &Path, entry: &mut EntryMeta) {
    entry.acl = macos_acl::read(path);
}

#[cfg(target_os = "macos")]
fn add_mac(path: &Path, meta: &Metadata, entry: &mut EntryMeta) {
    let mut xattrs = xattrs::all(path);
    let dir = volume_dir(path, entry.kind);
    entry.mac = Some(macos::describe(path, dir, meta, entry.kind, &mut xattrs));
    entry.xattrs = xattrs;
}

#[cfg(target_os = "linux")]
fn add_mac(_path: &Path, _meta: &Metadata, _entry: &mut EntryMeta) {}

/// Sets and clears macOS file flags, collecting failures.
pub fn apply_flags(
    paths: &[PathBuf],
    change: ModeChange,
    control: &crate::WalkControl,
) -> ApplyReport {
    #[cfg(target_os = "macos")]
    return apply_flags_with(&macos::System, paths, change, control);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (change, control);
        unsupported(paths)
    }
}

/// Removes the macOS download mark of the entry itself.
pub fn remove_quarantine(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    return macos::remove_quarantine(path);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// Applies attribute and access list changes, collecting failures. Windows only.
pub fn apply_windows(
    paths: &[PathBuf],
    change: &WindowsChange,
    control: &crate::WalkControl,
) -> ApplyReport {
    #[cfg(windows)]
    return apply_windows_with(&windows::System, paths, change, control);
    #[cfg(not(windows))]
    {
        let _ = (change, control);
        unsupported(paths)
    }
}

/// The account called `name`, e.g. `sam` or `DOMAIN\sam`.
pub fn lookup_account(name: &str) -> io::Result<Account> {
    if name.is_empty() || name.contains('\0') {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    #[cfg(windows)]
    return windows::lookup_account(name);
    #[cfg(not(windows))]
    Err(io::ErrorKind::Unsupported.into())
}

fn unsupported(paths: &[PathBuf]) -> ApplyReport {
    let mut report = ApplyReport::default();
    for path in paths {
        report.fail(path.clone(), io::ErrorKind::Unsupported.into());
    }
    report
}

/// The user and their own groups; empty where there are no Unix permissions.
pub fn identity() -> Identity {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    return unix::identity();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    Identity::default()
}

/// The name of the account fx runs as; `None` where the system does not tell.
pub fn current_user() -> Option<String> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    return unix::user_name(identity().uid);
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    None
}

/// There are no Unix permissions to write here.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn apply_permissions(
    paths: &[PathBuf],
    _change: &PermissionChange,
    _control: &crate::WalkControl,
) -> ApplyReport {
    unsupported(paths)
}

#[cfg(test)]
mod tests;
