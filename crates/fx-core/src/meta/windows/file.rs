//! Attributes, identity, names and data streams of one entry.

use super::{checked, narrow, open, wide};
use crate::meta::WinVolume;
use crate::meta::streams::{Stream, ZONE_STREAM, stream_name, stream_path, zone_id};
use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::{fs, mem, ptr};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_NORMAL, FILE_STANDARD_INFO, FileStandardInfo,
    FindClose, FindFirstStreamW, FindNextStreamW, FindStreamInfoStandard,
    GetFileInformationByHandle, GetFileInformationByHandleEx, GetShortPathNameW,
    GetVolumeInformationW, GetVolumePathNameW, SetFileAttributesW, WIN32_FIND_STREAM_DATA,
};

/// A download mark is a few lines; anything larger is not read.
const MARK_LIMIT: u64 = 4096;

pub(super) fn attributes(path: &Path) -> io::Result<u32> {
    Ok(fs::symlink_metadata(path)?.file_attributes())
}

/// Sets the attributes of the entry itself.
pub(super) fn set_attributes(path: &Path, attributes: u32) -> io::Result<()> {
    let path = crate::sys::windows::wide_path(path);
    // Zero is not accepted; "normal" stands for no attribute.
    let attributes = match attributes {
        0 => FILE_ATTRIBUTE_NORMAL,
        other => other,
    };
    // SAFETY: `path` is NUL-terminated and not kept by the call.
    checked(unsafe { SetFileAttributesW(path.as_ptr(), attributes) })
}

/// Allocated bytes of the entry.
pub(in crate::meta) fn allocated(path: &Path) -> Option<u64> {
    let handle = open(path, 0).ok()?;
    let mut info = FILE_STANDARD_INFO::default();
    let size = mem::size_of_val(&info) as u32;
    // SAFETY: `info` is writable for exactly `size` bytes and the handle is open.
    let ok = unsafe {
        GetFileInformationByHandleEx(handle.0, FileStandardInfo, (&raw mut info).cast(), size)
    };
    (ok != 0).then(|| u64::try_from(info.AllocationSize).ok())?
}

/// File ID and number of hard links.
// ponytail: the 64-bit index; ReFS has 128-bit ids, read `FileIdInfo` if those must be exact.
pub(super) fn identity(path: &Path) -> Option<(u64, u32)> {
    let handle = open(path, 0).ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open and `info` is a valid output.
    checked(unsafe { GetFileInformationByHandle(handle.0, &mut info) }).ok()?;
    let id = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Some((id, info.nNumberOfLinks))
}

pub(super) fn volume(path: &Path) -> Option<WinVolume> {
    let path = crate::sys::windows::wide_path(path);
    let mut root = vec![0u16; path.len() + 1];
    // SAFETY: `path` is NUL-terminated and `root` holds the length passed.
    let ok = unsafe { GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), root.len() as u32) };
    checked(ok).ok()?;
    let (mut label, mut serial) = ([0u16; 261], 0);
    // SAFETY: `root` is NUL-terminated, `label` holds the length passed, the rest is optional.
    let ok = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            label.as_mut_ptr(),
            label.len() as u32,
            &mut serial,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        )
    };
    checked(ok).ok()?;
    let root = narrow(&root);
    let root = root.strip_prefix(r"\\?\").unwrap_or(&root).to_owned();
    Some(WinVolume {
        label: narrow(&label),
        root,
        serial,
    })
}

/// The 8.3 name when it differs from the long one.
pub(super) fn short_name(path: &Path) -> Option<String> {
    let long = crate::sys::windows::wide_path(path);
    // SAFETY: `long` is NUL-terminated; a null buffer of length 0 asks for the size.
    let needed = unsafe { GetShortPathNameW(long.as_ptr(), ptr::null_mut(), 0) };
    let mut short = vec![0u16; needed as usize];
    // SAFETY: `short` holds exactly the length passed.
    let written = unsafe { GetShortPathNameW(long.as_ptr(), short.as_mut_ptr(), needed) };
    if written == 0 || written >= needed {
        return None;
    }
    let short = narrow(&short);
    let name = short.rsplit('\\').next()?;
    let long_name = path.file_name()?.to_string_lossy();
    (!name.eq_ignore_ascii_case(&long_name)).then(|| name.to_owned())
}

/// The named data streams; empty on file systems without them.
pub(super) fn streams(path: &Path) -> Vec<Stream> {
    let wide = wide(path);
    let mut data = WIN32_FIND_STREAM_DATA::default();
    let out = (&raw mut data).cast();
    // SAFETY: `wide` is NUL-terminated and `data` is the structure the info level asks for.
    let find = unsafe { FindFirstStreamW(wide.as_ptr(), FindStreamInfoStandard, out, 0) };
    if find == INVALID_HANDLE_VALUE {
        return Vec::new();
    }
    let mut found = Vec::new();
    loop {
        found.extend(stream(path, &data));
        // SAFETY: `find` is open and `data` is valid for the next record.
        if unsafe { FindNextStreamW(find, (&raw mut data).cast()) } == 0 {
            break;
        }
    }
    // SAFETY: `find` came from FindFirstStreamW and is closed once.
    unsafe { FindClose(find) };
    found
}

fn stream(path: &Path, data: &WIN32_FIND_STREAM_DATA) -> Option<Stream> {
    let raw = narrow(&data.cStreamName);
    let name = stream_name(&raw)?;
    let zone = (name == ZONE_STREAM)
        .then(|| read_mark(path))
        .flatten()
        .and_then(|text| zone_id(&text));
    Some(Stream {
        name: name.to_owned(),
        size: u64::try_from(data.StreamSize).unwrap_or_default(),
        zone,
    })
}

fn read_mark(path: &Path) -> Option<String> {
    let file = fs::File::open(stream_path(path, ZONE_STREAM)).ok()?;
    let mut text = Vec::new();
    file.take(MARK_LIMIT).read_to_end(&mut text).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}
