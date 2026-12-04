//! The shell namespace calls behind portable devices. Shell items belong to the apartment that made them,
//! so each file system call enters its own and drops every item before it leaves.

use super::{error_of_hresult, is_portable_parsing_name, segment_name, system_time_of_filetime};
use crate::fs::{FsError, FsResult};
use crate::listing::EntryKind;
use crate::remote_path::RemotePath;
use std::collections::HashSet;
use std::time::SystemTime;
use windows::Win32::Storage::EnhancedStorage::{PKEY_DateModified, PKEY_Size};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx,
};
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_ComputerFolder, IEnumShellItems, IShellItem, IShellItem2,
    KF_FLAG_DEFAULT, SHCreateItemFromParsingName, SHGetKnownFolderItem, SIGDN,
    SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEEDITING,
};
use windows::core::{HSTRING, Interface};

/// Holds COM open on this thread. Declare it before any shell item so the items drop first.
pub(super) struct Apartment(bool);

impl Apartment {
    pub(super) fn enter() -> Self {
        // SAFETY: balanced by the `CoUninitialize` in `drop` when this call succeeded.
        let entered = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        Self(entered)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: pairs with the successful `CoInitializeEx` of `enter`.
            unsafe { CoUninitialize() };
        }
    }
}

pub(super) fn shell_error(error: windows::core::Error) -> FsError {
    error_of_hresult(error.code().0, error.message())
}

pub(super) fn item_from_parsing_name(name: &str) -> FsResult<IShellItem> {
    let name = HSTRING::from(name);
    // SAFETY: `name` is a valid NUL-terminated string for the call.
    unsafe { SHCreateItemFromParsingName(&name, None::<&IBindCtx>) }.map_err(shell_error)
}

fn display_name(item: &IShellItem, kind: SIGDN) -> FsResult<String> {
    // SAFETY: the shell allocates the string; it is freed below after the copy.
    let raw = unsafe { item.GetDisplayName(kind) }.map_err(shell_error)?;
    // SAFETY: `raw` is a NUL-terminated string just returned by the shell.
    let text = unsafe { raw.to_string() }.map_err(|e| FsError::Protocol(e.to_string()));
    // SAFETY: `raw` came from the shell's task allocator and is not used again.
    unsafe { CoTaskMemFree(Some(raw.as_ptr().cast_const().cast())) };
    text
}

pub(super) fn children(folder: &IShellItem) -> FsResult<Vec<IShellItem>> {
    // SAFETY: plain interface calls on live items.
    let items: IEnumShellItems =
        unsafe { folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems) }.map_err(shell_error)?;
    let mut found = Vec::new();
    loop {
        let mut slot = [None];
        let mut fetched = 0u32;
        // SAFETY: `slot` holds one slot and `fetched` receives how many were filled.
        unsafe { items.Next(&mut slot, Some(&mut fetched)) }.map_err(shell_error)?;
        match slot[0].take() {
            Some(item) if fetched > 0 => found.push(item),
            _ => return Ok(found),
        }
    }
}

pub(super) struct ItemInfo {
    pub name: String,
    pub kind: EntryKind,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
}

fn kind_of(item: &IShellItem) -> EntryKind {
    // SAFETY: plain query on a live item.
    let flags = unsafe { item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM) }.map_or(0, |f| f.0);
    // A file that opens as a folder, such as an archive, is still a file.
    if flags & SFGAO_FOLDER.0 != 0 && flags & SFGAO_STREAM.0 == 0 {
        return EntryKind::Dir;
    }
    EntryKind::File
}

pub(super) fn child_names(folder: &IShellItem) -> FsResult<HashSet<String>> {
    children(folder)?
        .iter()
        .map(|child| {
            Ok(segment_name(&display_name(
                child,
                SIGDN_PARENTRELATIVEEDITING,
            )?))
        })
        .collect()
}

pub(super) fn is_folder(item: &IShellItem) -> bool {
    kind_of(item) == EntryKind::Dir
}

pub(super) fn describe(item: &IShellItem) -> FsResult<ItemInfo> {
    let name = segment_name(&display_name(item, SIGDN_PARENTRELATIVEEDITING)?);
    let kind = kind_of(item);
    let props = item.cast::<IShellItem2>().ok();
    let size = props
        .as_ref()
        .filter(|_| kind == EntryKind::File)
        // SAFETY: plain property read on a live item.
        .and_then(|p| unsafe { p.GetUInt64(&PKEY_Size) }.ok());
    let modified = props
        .as_ref()
        // SAFETY: plain property read on a live item.
        .and_then(|p| unsafe { p.GetFileTime(&PKEY_DateModified) }.ok())
        .and_then(|ft| {
            system_time_of_filetime(
                u64::from(ft.dwHighDateTime) << 32 | u64::from(ft.dwLowDateTime),
            )
        });
    Ok(ItemInfo {
        name,
        kind,
        size,
        modified,
    })
}

pub(super) fn find_child(folder: &IShellItem, name: &str) -> FsResult<IShellItem> {
    for child in children(folder)? {
        let child_name = segment_name(&display_name(&child, SIGDN_PARENTRELATIVEEDITING)?);
        if child_name == name {
            return Ok(child);
        }
    }
    Err(FsError::NotFound)
}

/// The item at `path` on the device. An unreachable device is a lost connection, not a missing folder.
pub(super) fn resolve(device: &str, path: &RemotePath) -> FsResult<IShellItem> {
    let mut item = item_from_parsing_name(device)
        .map_err(|_| FsError::Connection("the device is not connected".to_owned()))?;
    for segment in path.components() {
        item = find_child(&item, segment)?;
    }
    Ok(item)
}

/// Phones and cameras connected right now, as (shell parsing name, display name).
pub fn list_devices() -> Vec<(String, String)> {
    let _apartment = Apartment::enter();
    devices_in_this_pc().unwrap_or_else(|err| {
        log::debug!("cannot list portable devices: {err}");
        Vec::new()
    })
}

fn devices_in_this_pc() -> FsResult<Vec<(String, String)>> {
    // SAFETY: plain shell query.
    let computer: IShellItem =
        unsafe { SHGetKnownFolderItem(&FOLDERID_ComputerFolder, KF_FLAG_DEFAULT, None) }
            .map_err(shell_error)?;
    let devices = children(&computer)?
        .iter()
        .filter_map(|item| {
            let parsing = display_name(item, SIGDN_DESKTOPABSOLUTEPARSING).ok()?;
            let label = display_name(item, SIGDN_NORMALDISPLAY).ok()?;
            is_portable_parsing_name(&parsing).then_some((parsing, label))
        })
        .collect();
    Ok(devices)
}
