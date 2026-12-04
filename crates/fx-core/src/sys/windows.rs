//! Windows backend: bulk directory enumeration via `GetFileInformationByHandleEx`.
use super::probe_cache::{TtlCache, cached};
use crate::listing::{known_birth_time, push_wtf8_from_utf16};
use crate::{EntryKind, FsCaps, FsKind, Listing, StorageKind, Strategy, VolumeInfo};

use std::cell::RefCell;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{io, mem, ptr};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_INVALID_LEVEL, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES,
    ERROR_NOT_SUPPORTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE, NO_ERROR,
};
use windows_sys::Win32::NetworkManagement::WNet::WNetGetConnectionW;
use windows_sys::Win32::Storage::FileSystem::{
    BusTypeUsb, CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_BOTH_DIR_INFO,
    FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo, GetDriveTypeW,
    GetFileInformationByHandleEx, GetVolumeInformationByHandleW, GetVolumeNameForVolumeMountPointW,
    GetVolumePathNameW, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{
    DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery,
    STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_ID, STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
    StorageDeviceSeekPenaltyProperty,
};

pub(crate) const MAX_PATH: usize = 260;
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_REMOTE: u32 = 4;
/// `winnt.h`: the volume can share clusters between files (ReFS, Dev Drive block cloning).
const FILE_SUPPORTS_BLOCK_REFCOUNTING: u32 = 0x0800_0000;
/// Reparse tags with this bit are name surrogates (symlinks, junctions): what std calls a symlink.
const REPARSE_TAG_NAME_SURROGATE: u32 = 0x2000_0000;
/// 100 ns ticks between 1601-01-01 and 1970-01-01.
const TICKS_TO_UNIX_EPOCH: i64 = 116_444_736_000_000_000;

pub(crate) struct Handle(pub(crate) HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by CreateFileW and is closed exactly once.
        unsafe { CloseHandle(self.0) };
    }
}

fn last_error() -> io::Error {
    // SAFETY: plain thread-local error read.
    io::Error::from_raw_os_error(unsafe { GetLastError() } as i32)
}

/// NUL-terminated UTF-16. Paths of MAX_PATH or more get the `\\?\` prefix, which switches off
/// Win32 normalization, so the path is made absolute and normalized (`/`, `.`, `..`) first.
pub(crate) fn wide_path(path: &Path) -> Vec<u16> {
    let normalized = std::path::absolute(path);
    let mut w: Vec<u16> = normalized
        .as_deref()
        .unwrap_or(path)
        .as_os_str()
        .encode_wide()
        .collect();
    let verbatim = [b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];
    if w.len() >= MAX_PATH && normalized.is_ok() && !w.starts_with(&verbatim) {
        if w.starts_with(&[b'\\' as u16, b'\\' as u16]) {
            // \\server\share -> \\?\UNC\server\share
            w.splice(0..2, r"\\?\UNC\".encode_utf16());
        } else {
            w.splice(0..0, r"\\?\".encode_utf16());
        }
    }
    w.push(0);
    w
}

pub(crate) fn open(path: &[u16], access: u32) -> io::Result<Handle> {
    // SAFETY: `path` is NUL-terminated; other pointers are null as documented.
    let h = unsafe {
        CreateFileW(
            path.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        Err(last_error())
    } else {
        Ok(Handle(h))
    }
}

/// FILETIME ticks (since 1601) as `SystemTime`, equal to what std reports.
fn system_time(ticks: i64) -> Option<SystemTime> {
    let since_unix = ticks.checked_sub(TICKS_TO_UNIX_EPOCH)?;
    let d = Duration::new(
        since_unix.unsigned_abs() / 10_000_000,
        (since_unix.unsigned_abs() % 10_000_000) as u32 * 100,
    );
    if since_unix >= 0 {
        UNIX_EPOCH.checked_add(d)
    } else {
        UNIX_EPOCH.checked_sub(d)
    }
}

/// Appends one record; `name` is a reused scratch buffer for the WTF-8 name.
fn push_entry(
    info: &FILE_ID_BOTH_DIR_INFO,
    units: &[u16],
    name: &mut Vec<u8>,
    metadata: bool,
    out: &mut Listing,
) -> io::Result<()> {
    name.clear();
    push_wtf8_from_utf16(name, units);
    let attrs = info.FileAttributes;
    // EaSize carries the reparse tag when the reparse-point attribute is set.
    let kind = if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0
        && info.EaSize & REPARSE_TAG_NAME_SURROGATE != 0
    {
        EntryKind::Symlink
    } else if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
        EntryKind::Dir
    } else {
        EntryKind::File
    };
    out.push_encoded(
        name,
        kind,
        attrs & FILE_ATTRIBUTE_HIDDEN != 0,
        info.FileId as u64,
    )?;
    let e = out.entries.last_mut().expect("just pushed");
    e.cloud = crate::cloud::status_from_attributes(attrs, kind == EntryKind::File);
    out.has_cloud |= e.cloud.is_some();
    if metadata {
        e.size = u64::try_from(info.EndOfFile).ok();
        e.modified = system_time(info.LastWriteTime);
        e.created = system_time(info.CreationTime).and_then(known_birth_time);
    }
    Ok(())
}

pub(crate) fn enumerate(
    dir: &Path,
    strategy: &Strategy,
    metadata: bool,
    out: &mut Listing,
) -> io::Result<()> {
    let handle = open(&wide_path(dir), FILE_LIST_DIRECTORY)?;
    let first = out.entries.len();
    let read = with_buffer(strategy.buf_size.max(4096) / 8, |buf| {
        read_blocks(&handle, buf, metadata, out)
    });
    match read {
        // Not a directory, or a filesystem without this info class: nothing has been
        // pushed yet, so std can redo (and correctly classify) the whole directory.
        Err(e) if out.entries.len() == first && is_unsupported(&e) => {
            log::debug!(
                "bulk listing unsupported for {}: {e}; using std",
                dir.display()
            );
            super::std_fs::enumerate(dir, strategy, metadata, out)
        }
        read => read,
    }
}

fn is_unsupported(err: &io::Error) -> bool {
    let unsupported = [
        ERROR_INVALID_PARAMETER,
        ERROR_INVALID_LEVEL,
        ERROR_NOT_SUPPORTED,
    ];
    err.raw_os_error()
        .is_some_and(|e| unsupported.iter().any(|&u| u as i32 == e))
}

thread_local! {
    static DIR_BUF: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// Lends this thread's directory read buffer, grown to `words` u64s. `f` must not re-enter `enumerate`.
fn with_buffer<R>(words: usize, f: impl FnOnce(&mut [u64]) -> R) -> R {
    DIR_BUF.with_borrow_mut(|buf| {
        if buf.len() < words {
            buf.resize(words, 0);
        }
        f(&mut buf[..words])
    })
}

/// Fetches record batches until the directory ends. The u64 elements give the 8-byte alignment
/// that entries keep via `NextEntryOffset`.
fn read_blocks(
    handle: &Handle,
    buf: &mut [u64],
    metadata: bool,
    out: &mut Listing,
) -> io::Result<()> {
    let buf_bytes = (buf.len() * 8) as u32;
    let mut class = FileIdBothDirectoryRestartInfo;
    let mut name = Vec::new();
    loop {
        // SAFETY: `buf` is valid for `buf_bytes` writable bytes.
        let ok = unsafe {
            GetFileInformationByHandleEx(handle.0, class, buf.as_mut_ptr().cast(), buf_bytes)
        };
        class = FileIdBothDirectoryInfo;
        if ok == 0 {
            return match last_error() {
                e if e.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) => Ok(()),
                e => Err(e),
            };
        }
        push_batch(buf, &mut name, metadata, out)?;
    }
}

/// Walks the chain of records the kernel wrote at the start of `buf`.
fn push_batch(
    buf: &[u64],
    name: &mut Vec<u8>,
    metadata: bool,
    out: &mut Listing,
) -> io::Result<()> {
    let name_off = mem::offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
    let base = buf.as_ptr().cast::<u8>();
    let mut off = 0usize;
    loop {
        // SAFETY: the kernel filled a chain of 8-aligned records inside `buf`;
        // `off` follows NextEntryOffset and the name lies within the record.
        let (info, units) = unsafe {
            let info = &*base.add(off).cast::<FILE_ID_BOTH_DIR_INFO>();
            let n = info.FileNameLength as usize / 2;
            (
                info,
                std::slice::from_raw_parts(base.add(off + name_off).cast::<u16>(), n),
            )
        };
        if units != [b'.' as u16] && units != [b'.' as u16, b'.' as u16] {
            push_entry(info, units, name, metadata, out)?;
        }
        match info.NextEntryOffset {
            0 => return Ok(()),
            next => off += next as usize,
        }
    }
}

#[derive(Clone, Copy)]
struct DeviceClass {
    storage: StorageKind,
    removable: bool,
}

const NETWORK: DeviceClass = DeviceClass {
    storage: StorageKind::Network,
    removable: false,
};
const UNKNOWN: DeviceClass = DeviceClass {
    storage: StorageKind::Unknown,
    removable: false,
};

static DEVICES: Mutex<TtlCache<Vec<u16>, DeviceClass>> = Mutex::new(TtlCache::new());

pub(crate) fn detect_storage(path: &Path) -> StorageKind {
    device_class(&wide_path(path)).storage
}

fn is_unc_remote(w: &[u16]) -> bool {
    let unc = [b'\\' as u16, b'\\' as u16];
    let is_local_prefix = |s: &[u16]| {
        // \\?\C:\ or \\.\C:\ are local; \\?\UNC\ is not.
        s.len() > 4 && matches!(s[2], 0x3F | 0x2E) && s[3] == b'\\' as u16 && {
            let rest = &s[4..];
            !(rest.len() >= 4 && String::from_utf16_lossy(&rest[..4]).eq_ignore_ascii_case("UNC\\"))
        }
    };
    w.starts_with(&unc) && !is_local_prefix(w)
}

/// Keyed by the volume mount point, so the device is opened once per volume, not per navigation.
fn device_class(w: &[u16]) -> DeviceClass {
    if is_unc_remote(w) {
        return NETWORK;
    }
    let Some(root) = volume_root(w) else {
        log::debug!("storage unknown: no volume root");
        return UNKNOWN;
    };
    let key = root.iter().take_while(|&&c| c != 0).copied().collect();
    cached(&DEVICES, key, || probe_device(&root))
}

/// One volume handle serves both the seek-penalty and the bus-type query.
fn probe_device(root: &[u16]) -> DeviceClass {
    // SAFETY: GetVolumePathNameW NUL-terminates `root`.
    let drive = unsafe { GetDriveTypeW(root.as_ptr()) };
    if drive == DRIVE_REMOTE {
        return NETWORK;
    }
    let handle = open_volume(root);
    let storage = handle.as_ref().and_then(seek_penalty);
    let bus = handle.as_ref().and_then(bus_type);
    DeviceClass {
        storage: storage.unwrap_or(StorageKind::Unknown),
        removable: is_removable(drive, bus),
    }
}

/// The NUL-terminated mount point (such as `C:\`) of the volume holding the NUL-terminated `w`.
fn volume_root(w: &[u16]) -> Option<[u16; MAX_PATH + 1]> {
    let mut root = [0u16; MAX_PATH + 1];
    // SAFETY: `w` is NUL-terminated and `root` has the stated capacity.
    let ok = unsafe { GetVolumePathNameW(w.as_ptr(), root.as_mut_ptr(), root.len() as u32) };
    (ok != 0).then_some(root)
}

/// Opens the volume device behind the NUL-terminated mount point `root`, for storage queries.
fn open_volume(root: &[u16]) -> Option<Handle> {
    let mut volume = [0u16; 64];
    // SAFETY: `root` is NUL-terminated; `volume` has the stated capacity.
    if unsafe {
        GetVolumeNameForVolumeMountPointW(root.as_ptr(), volume.as_mut_ptr(), volume.len() as u32)
    } == 0
    {
        log::debug!("no volume name for mount point: {}", last_error());
        return None;
    }
    // `\\?\Volume{guid}\` -> `\\?\Volume{guid}` (a trailing slash would open the root dir).
    let len = volume.iter().position(|&c| c == 0)?;
    volume[len - 1] = 0;
    open(&volume[..len], 0)
        .inspect_err(|e| log::debug!("cannot open volume device: {e}"))
        .ok()
}

/// `IOCTL_STORAGE_QUERY_PROPERTY` for `id` into `out`; false if the device does not answer.
fn query_property<T>(handle: &Handle, id: STORAGE_PROPERTY_ID, out: &mut T) -> bool {
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: id,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut returned = 0u32;
    // SAFETY: in/out buffers are valid for the sizes passed.
    let ok = unsafe {
        DeviceIoControl(
            handle.0,
            IOCTL_STORAGE_QUERY_PROPERTY,
            ptr::from_ref(&query).cast(),
            mem::size_of_val(&query) as u32,
            ptr::from_mut(out).cast(),
            mem::size_of::<T>() as u32,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        log::debug!("storage property query failed: {}", last_error());
    }
    ok != 0
}

fn seek_penalty(handle: &Handle) -> Option<StorageKind> {
    // SAFETY: all-zero is a valid descriptor.
    let mut desc: DEVICE_SEEK_PENALTY_DESCRIPTOR = unsafe { mem::zeroed() };
    if !query_property(handle, StorageDeviceSeekPenaltyProperty, &mut desc) {
        None
    } else if desc.IncursSeekPenalty {
        Some(StorageKind::Hdd)
    } else {
        Some(StorageKind::Ssd)
    }
}

/// USB disks often report `DRIVE_FIXED`, so the bus type decides as well.
fn is_removable(drive_type: u32, bus_type: Option<i32>) -> bool {
    drive_type == DRIVE_REMOVABLE || bus_type == Some(BusTypeUsb)
}

fn bus_type(handle: &Handle) -> Option<i32> {
    // SAFETY: all-zero is a valid descriptor; only the fixed header is requested.
    let mut desc: STORAGE_DEVICE_DESCRIPTOR = unsafe { mem::zeroed() };
    query_property(handle, StorageDeviceProperty, &mut desc).then_some(desc.BusType)
}

pub(crate) fn network_share(drive: &str) -> Option<String> {
    let local: Vec<u16> = drive.encode_utf16().chain([0]).collect();
    let mut remote = [0u16; 1024];
    let mut len = remote.len() as u32;
    // SAFETY: `local` is NUL-terminated; `len` is the capacity of `remote` in UTF-16 units.
    let rc = unsafe { WNetGetConnectionW(local.as_ptr(), remote.as_mut_ptr(), &mut len) };
    if rc != NO_ERROR {
        return None;
    }
    let end = remote.iter().position(|&c| c == 0).unwrap_or(remote.len());
    Some(String::from_utf16_lossy(&remote[..end]))
}

pub(crate) fn volume_info(path: &Path) -> VolumeInfo {
    let w = wide_path(path);
    let class = device_class(&w);
    let unknown = VolumeInfo {
        storage: class.storage,
        ..VolumeInfo::unknown(None)
    };
    let handle = match open(&w, 0) {
        Ok(handle) => handle,
        Err(e) => {
            log::warn!("cannot probe volume of {}: {e}", path.display());
            return unknown;
        }
    };
    let (mut serial, mut flags) = (0u32, 0u32);
    let mut name = [0u16; MAX_PATH + 1];
    // SAFETY: out-pointers are valid; `name` has the stated capacity; unused buffers are null.
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            handle.0,
            ptr::null_mut(),
            0,
            &mut serial,
            ptr::null_mut(),
            &mut flags,
            name.as_mut_ptr(),
            name.len() as u32,
        )
    };
    if ok == 0 {
        log::warn!(
            "cannot probe filesystem of {}: {}",
            path.display(),
            last_error()
        );
        return unknown;
    }
    let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    let fs = FsKind::from_name(&String::from_utf16_lossy(&name[..len]));
    let mut caps = FsCaps::for_fs(fs);
    caps.clone = flags & FILE_SUPPORTS_BLOCK_REFCOUNTING != 0;
    VolumeInfo {
        id: Some(u64::from(serial)),
        fs,
        storage: if class.removable {
            StorageKind::Removable
        } else {
            class.storage
        },
        caps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetime_matches_std() {
        // 2001-09-09T01:46:40Z = 1_000_000_000 s after the Unix epoch.
        let t = system_time(TICKS_TO_UNIX_EPOCH + 10_000_000_000_000_000).unwrap();
        assert_eq!(t, UNIX_EPOCH + Duration::from_secs(1_000_000_000));
        assert_eq!(
            system_time(TICKS_TO_UNIX_EPOCH - 10_000_000).unwrap(),
            UNIX_EPOCH - Duration::from_secs(1)
        );
    }

    #[test]
    fn long_paths_get_verbatim_prefix() {
        let long = format!(r"C:\{}", "a".repeat(300));
        let w = wide_path(Path::new(&long));
        assert!(w.starts_with(&r"\\?\C:\".encode_utf16().collect::<Vec<_>>()));
        let unc = format!(r"\\srv\share\{}", "a".repeat(300));
        let w = wide_path(Path::new(&unc));
        assert!(w.starts_with(&r"\\?\UNC\srv".encode_utf16().collect::<Vec<_>>()));
    }

    #[test]
    fn usb_bus_or_removable_drive_is_removable() {
        assert!(is_removable(DRIVE_REMOVABLE, None));
        assert!(is_removable(3, Some(BusTypeUsb)));
        assert!(!is_removable(3, Some(17))); // NVMe
        assert!(!is_removable(3, None));
    }

    #[test]
    fn unc_is_network() {
        assert_eq!(
            detect_storage(Path::new(r"\\server\share\dir")),
            StorageKind::Network
        );
    }
}
