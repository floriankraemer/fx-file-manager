//! Thin wrappers around the Windows calls; every decision is made in the portable modules.

mod file;
mod security;
mod version;

use super::Space;
use crate::meta::winmeta::redirects;
use crate::meta::{Dacl, EntryKind, WinMeta, WindowsStore};
use std::any::Any;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::{io, ptr};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FileAttributeTagInfo, GetDiskFreeSpaceExW, GetFileInformationByHandleEx,
    OPEN_EXISTING,
};

pub(super) use file::allocated;
pub(super) use security::lookup_account;

/// NUL-terminated UTF-16.
fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// The text up to the first NUL.
fn narrow(units: &[u16]) -> String {
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

fn checked(ok: i32) -> io::Result<()> {
    match ok {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateFileW and is closed exactly once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Opens the entry itself, never what a link points to.
fn open(path: &Path, access: u32) -> io::Result<Handle> {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    open_shared(path, access, share)
}

fn open_shared(path: &Path, access: u32, share: u32) -> io::Result<Handle> {
    let path = crate::sys::windows::wide_path(path);
    // SAFETY: `path` is NUL-terminated; the other pointers are null as documented.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            access,
            share,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        )
    };
    match handle == INVALID_HANDLE_VALUE {
        true => Err(io::Error::last_os_error()),
        false => Ok(Handle(handle)),
    }
}

/// The attributes of the open entry; an error when it is a link or junction.
fn real_attributes(handle: &Handle) -> io::Result<u32> {
    let mut info = FILE_ATTRIBUTE_TAG_INFO::default();
    let size = std::mem::size_of_val(&info) as u32;
    // SAFETY: `info` is writable for exactly `size` bytes and the handle is open.
    checked(unsafe {
        GetFileInformationByHandleEx(handle.0, FileAttributeTagInfo, (&raw mut info).cast(), size)
    })?;
    match redirects(info.FileAttributes, info.ReparseTag) {
        true => Err(io::ErrorKind::Unsupported.into()),
        false => Ok(info.FileAttributes),
    }
}

/// Data access without delete sharing: while the handle lives, the folder cannot be renamed or
/// removed, and NTFS refuses to rename the folders above one that is open.
fn pin_folder(path: &Path) -> io::Result<Handle> {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
    let handle = open_shared(path, FILE_LIST_DIRECTORY, share)?;
    match real_attributes(&handle)? & FILE_ATTRIBUTE_DIRECTORY {
        0 => Err(io::ErrorKind::NotADirectory.into()),
        _ => Ok(handle),
    }
}

pub(super) fn space(dir: &Path) -> Option<Space> {
    let wide = wide(dir);
    let (mut free, mut total) = (0, 0);
    // SAFETY: `wide` is NUL-terminated, both outputs are valid, the third is optional.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, ptr::null_mut()) };
    (ok != 0).then_some(Space { free, total })
}

/// Everything extra about `path`; what the system will not tell stays empty.
pub(super) fn describe(path: &Path, kind: EntryKind) -> WinMeta {
    let link = kind == EntryKind::Symlink;
    let (file_id, links) = file::identity(path).unzip();
    WinMeta {
        attributes: file::attributes(path).unwrap_or_default(),
        file_id,
        links,
        volume: file::volume(path),
        short_name: file::short_name(path),
        // Both would be read from the target of a link.
        version: (kind == EntryKind::File && version::has_resource(path))
            .then(|| version::read(path))
            .flatten(),
        streams: match link {
            true => Vec::new(),
            false => file::streams(path),
        },
        security: (!link)
            .then(|| security::read(path, kind == EntryKind::Dir))
            .flatten(),
    }
}

/// The real [`WindowsStore`].
pub(super) struct System;

impl WindowsStore for System {
    fn attributes(&self, path: &Path) -> io::Result<u32> {
        file::attributes(path)
    }

    fn set_attributes(&self, path: &Path, attributes: u32) -> io::Result<()> {
        file::set_attributes(path, attributes)
    }

    fn dacl(&self, path: &Path) -> io::Result<(Option<Dacl>, bool)> {
        security::dacl(path)
    }

    fn set_dacl(&self, path: &Path, dacl: &Dacl, protected: bool) -> io::Result<()> {
        security::set_dacl(path, dacl, protected)
    }

    fn pin(&self, folder: &Path) -> io::Result<Box<dyn Any>> {
        Ok(Box::new(pin_folder(folder)?))
    }
}

#[cfg(test)]
mod tests;
