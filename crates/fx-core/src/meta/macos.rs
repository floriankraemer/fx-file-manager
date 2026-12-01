//! Flags, type, volume and download mark on macOS. Nothing follows a final symlink.

use super::{FlagStore, MacMeta, MacVolume, QUARANTINE, Xattr, volume_name};
use crate::listing::EntryKind;
use std::ffi::{CStr, CString, c_char, c_void};
use std::fs::{self, Metadata};
use std::io;
use std::mem::MaybeUninit;
use std::os::darwin::fs::MetadataExt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr;

const UTF8: u32 = 0x0800_0100;
/// Uniform type identifiers are short reverse domain names.
const TYPE_BUFFER: usize = 512;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFURLTypeIdentifierKey: *const c_void;
    fn CFURLCreateFromFileSystemRepresentation(
        allocator: *const c_void,
        bytes: *const u8,
        length: isize,
        is_directory: u8,
    ) -> *const c_void;
    fn CFURLCopyResourcePropertyForKey(
        url: *const c_void,
        key: *const c_void,
        value: *mut *const c_void,
        error: *mut *const c_void,
    ) -> u8;
    fn CFStringGetCString(
        string: *const c_void,
        buffer: *mut c_char,
        size: isize,
        encoding: u32,
    ) -> u8;
    fn CFRelease(object: *const c_void);
}

/// `dir` is the folder whose volume holds the entry. Decoded attributes leave `xattrs`.
pub(super) fn describe(
    path: &Path,
    dir: &Path,
    meta: &Metadata,
    kind: EntryKind,
    xattrs: &mut Vec<Xattr>,
) -> MacMeta {
    let mut mac = MacMeta {
        flags: meta.st_flags(),
        type_id: type_id(path, kind == EntryKind::Dir),
        volume: volume(dir),
        ..MacMeta::default()
    };
    mac.take_xattrs(xattrs);
    mac
}

/// The resource values of a link describe the link.
fn type_id(path: &Path, is_dir: bool) -> Option<String> {
    let bytes = path.as_os_str().as_bytes();
    let length = isize::try_from(bytes.len()).ok()?;
    // SAFETY: `bytes` is valid for `length` bytes; the default allocator is null.
    let url = unsafe {
        CFURLCreateFromFileSystemRepresentation(ptr::null(), bytes.as_ptr(), length, is_dir.into())
    };
    if url.is_null() {
        return None;
    }
    let mut value = ptr::null();
    // SAFETY: `url` is live, the key is a system constant and `value` receives an owned string.
    let found = unsafe {
        CFURLCopyResourcePropertyForKey(url, kCFURLTypeIdentifierKey, &mut value, ptr::null_mut())
    };
    // SAFETY: `url` was created above and is not used again.
    unsafe { CFRelease(url) };
    if found == 0 || value.is_null() {
        return None;
    }
    let text = string(value);
    // SAFETY: `value` follows the copy rule and is not used again.
    unsafe { CFRelease(value) };
    text
}

fn string(value: *const c_void) -> Option<String> {
    let mut buffer = [0 as c_char; TYPE_BUFFER];
    // SAFETY: `value` is a live CFString and the size is that of `buffer`.
    let fits =
        unsafe { CFStringGetCString(value, buffer.as_mut_ptr(), TYPE_BUFFER as isize, UTF8) };
    if fits == 0 {
        return None;
    }
    // SAFETY: a successful call wrote a NUL-terminated string into `buffer`.
    let text = unsafe { CStr::from_ptr(buffer.as_ptr()) };
    Some(text.to_string_lossy().into_owned())
}

fn volume(dir: &Path) -> Option<MacVolume> {
    let mount_point = mount_point(dir)?;
    let links = fs::read_dir("/Volumes").into_iter().flatten().flatten();
    let links = links.filter_map(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        Some((name, fs::read_link(entry.path()).ok()?))
    });
    Some(MacVolume {
        name: volume_name(&mount_point, links),
        mount_point,
    })
}

fn mount_point(dir: &Path) -> Option<PathBuf> {
    let dir = CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut stat = MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: `dir` is NUL-terminated and `stat` has room for the result.
    if unsafe { libc::statfs(dir.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: a successful call filled the structure.
    let stat = unsafe { stat.assume_init() };
    // SAFETY: the system NUL-terminates the mount point inside the array.
    let name = unsafe { CStr::from_ptr(stat.f_mntonname.as_ptr()) };
    Some(std::ffi::OsString::from_vec(name.to_bytes().to_vec()).into())
}

pub(super) struct System;

impl FlagStore for System {
    fn flags(&self, path: &Path) -> io::Result<u32> {
        Ok(fs::symlink_metadata(path)?.st_flags())
    }

    fn set_flags(&self, path: &Path, flags: u32) -> io::Result<()> {
        let path = CString::new(path.as_os_str().as_bytes())?;
        // SAFETY: `path` is NUL-terminated and outlives the call.
        match unsafe { libc::lchflags(path.as_ptr(), flags) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

pub(super) fn remove_quarantine(path: &Path) -> io::Result<()> {
    Ok(rustix::fs::lremovexattr(path, QUARANTINE)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::fs::{XattrFlags, lsetxattr};

    #[test]
    fn flags_type_volume_and_mark_are_read_and_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, b"").unwrap();
        lsetxattr(&path, QUARANTINE, b"0081;1;curl;", XattrFlags::empty()).unwrap();
        let meta = crate::meta::read(&path).unwrap().mac.unwrap();
        assert_eq!(meta.type_id.as_deref(), Some("public.plain-text"));
        assert!(meta.volume.is_some() && meta.quarantine.is_some());
        let flags = System.flags(&path).unwrap();
        System
            .set_flags(&path, flags | super::super::FLAG_HIDDEN)
            .unwrap();
        assert_ne!(System.flags(&path).unwrap() & super::super::FLAG_HIDDEN, 0);
        remove_quarantine(&path).unwrap();
        assert!(remove_quarantine(&path).is_err(), "no mark left");
        assert!(System.flags(&dir.path().join("gone")).is_err());
    }
}
