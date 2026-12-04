//! Phones and cameras behind the Windows portable-device shell namespace, browsed as a [`FileSystem`](crate::FileSystem).
//!
//! A device has no path on disk, so it is addressed as `wpd://<server>/<folder>/<file>`: the server id is the
//! hex of the shell parsing name that identifies the device, and the path holds the display names of the
//! folders below it, starting with the device's storages.

#[cfg(windows)]
mod com;
#[cfg(windows)]
mod fs;

#[cfg(windows)]
pub use com::list_devices;
#[cfg(windows)]
pub use fs::PortableFs;

use crate::fs::{FileSystem, FsError, FsResult};
use crate::location::{ProviderKind, RemoteLocation, ServerId};
use crate::remote_path::RemotePath;
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(any(windows, test))]
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(any(windows, test))]
/// Seconds from 1601-01-01 (a zero FILETIME) to 1970-01-01.
const FILETIME_UNIX_OFFSET_SECS: u64 = 11_644_473_600;
#[cfg(any(windows, test))]
const FILETIME_TICKS_PER_SEC: u64 = 10_000_000;
#[cfg(any(windows, test))]
/// The device interface class of portable devices; its GUID is part of their shell parsing name.
const WPD_INTERFACE_CLASS: &str = "{6ac27878-a6fa-4155-ba85-f98f491d4f33}";

/// The server id that names the device with shell parsing name `device_id`.
pub fn server_id(device_id: &str) -> ServerId {
    let hex: String = device_id.bytes().map(|b| format!("{b:02x}")).collect();
    ServerId::new(&hex).expect("hex digits are valid in a server id")
}

/// The shell parsing name behind a server id made by [`server_id`].
pub fn device_id(server: &ServerId) -> Option<String> {
    let hex = server.as_str().as_bytes();
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes: Option<Vec<u8>> = hex
        .chunks(2)
        .map(|pair| {
            let digits = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(digits, 16).ok()
        })
        .collect();
    String::from_utf8(bytes?).ok()
}

/// The location of the root of a device, which lists its storages.
pub fn device_location(device_id: &str) -> RemoteLocation {
    RemoteLocation {
        kind: ProviderKind::Portable,
        server: server_id(device_id),
        path: RemotePath::root(),
    }
}

/// The root of a device as the path a sidebar place carries; see `From<PathBuf> for Location`.
pub fn device_place_path(device_id: &str) -> PathBuf {
    PathBuf::from(device_location(device_id).to_string())
}

#[cfg(any(windows, test))]
/// Whether a shell item of This PC, by its parsing name, is a phone or camera and not a drive or a network place.
pub(crate) fn is_portable_parsing_name(parsing_name: &str) -> bool {
    parsing_name
        .to_ascii_lowercase()
        .contains(WPD_INTERFACE_CLASS)
}

#[cfg(any(windows, test))]
/// A shell item name stands for one path segment, so it cannot contain the separator.
pub(crate) fn segment_name(display_name: &str) -> String {
    display_name.replace('/', "_")
}

#[cfg(any(windows, test))]
/// A FILETIME (100 ns ticks since 1601) as a `SystemTime`; zero means unknown.
pub(crate) fn system_time_of_filetime(ticks: u64) -> Option<SystemTime> {
    let since_1601 = Duration::new(
        ticks / FILETIME_TICKS_PER_SEC,
        u32::try_from(ticks % FILETIME_TICKS_PER_SEC * 100).ok()?,
    );
    let unix_offset = Duration::from_secs(FILETIME_UNIX_OFFSET_SECS);
    (ticks != 0)
        .then(|| UNIX_EPOCH.checked_sub(unix_offset)?.checked_add(since_1601))
        .flatten()
}

#[cfg(any(windows, test))]
const HRESULT_NOT_FOUND: [u32; 3] = [0x8007_0002, 0x8007_0003, 0x8000_000F];
#[cfg(any(windows, test))]
const HRESULT_DENIED: [u32; 2] = [0x8007_0005, 0x8007_0013];
#[cfg(any(windows, test))]
const HRESULT_EXISTS: [u32; 2] = [0x8007_00B7, 0x8007_0050];
#[cfg(any(windows, test))]
/// The device was unplugged or locked: not ready, device gone, device not connected, gen failure.
const HRESULT_DEVICE_GONE: [u32; 5] = [
    0x8007_0015,
    0x8007_001F,
    0x8007_048F,
    0x8007_0457,
    0x8007_0079,
];

#[cfg(any(windows, test))]
/// Maps an HRESULT of the shell to the error the UI understands; `message` is what Windows says about it.
pub(crate) fn error_of_hresult(code: i32, message: String) -> FsError {
    let code = code as u32;
    let is = |set: &[u32]| set.contains(&code);
    match code {
        _ if is(&HRESULT_NOT_FOUND) => FsError::NotFound,
        _ if is(&HRESULT_DENIED) => FsError::PermissionDenied,
        _ if is(&HRESULT_EXISTS) => FsError::AlreadyExists,
        _ if is(&HRESULT_DEVICE_GONE) => FsError::Connection(message),
        _ => FsError::Protocol(message),
    }
}

/// Opens the device behind `server` for browsing. Windows only; nothing is read until the first call on it.
pub fn open(server: &ServerId) -> FsResult<Arc<dyn FileSystem>> {
    open_device(server)
}

#[cfg(windows)]
fn open_device(server: &ServerId) -> FsResult<Arc<dyn FileSystem>> {
    let device = device_id(server).ok_or(FsError::NotFound)?;
    Ok(Arc::new(PortableFs::new(device)))
}

#[cfg(not(windows))]
fn open_device(_server: &ServerId) -> FsResult<Arc<dyn FileSystem>> {
    Err(FsError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_id_round_trips_a_parsing_name() {
        let name = r"::{20D04FE0}\\?\usb#vid_04e8#{6ac27878-a6fa-4155-ba85-f98f491d4f33}";
        assert_eq!(device_id(&server_id(name)).as_deref(), Some(name));
    }

    #[test]
    fn device_url_parses_back_to_a_portable_location() {
        let path = device_place_path("abc");
        let location = crate::Location::from(path);
        assert!(location.is_remote());
    }

    #[test]
    fn only_wpd_parsing_names_are_portable() {
        assert!(is_portable_parsing_name(
            "\\\\?\\usb#x#{6AC27878-A6FA-4155-BA85-F98F491D4F33}"
        ));
        assert!(!is_portable_parsing_name("C:\\"));
    }

    #[test]
    fn filetime_zero_is_unknown_and_unix_epoch_maps() {
        assert_eq!(system_time_of_filetime(0), None);
        let epoch = FILETIME_UNIX_OFFSET_SECS * FILETIME_TICKS_PER_SEC;
        assert_eq!(system_time_of_filetime(epoch), Some(UNIX_EPOCH));
    }

    #[test]
    fn separators_in_names_are_replaced() {
        assert_eq!(segment_name("a/b"), "a_b");
    }

    #[test]
    fn a_device_id_that_is_not_made_by_server_id_is_rejected() {
        let id = |text: &str| ServerId::new(text).unwrap();
        assert_eq!(device_id(&id("abc")), None);
        assert_eq!(device_id(&id("zz")), None);
        assert_eq!(device_id(&id("ff")), None);
    }

    #[test]
    fn a_device_root_is_a_portable_location_below_its_server() {
        let location = device_location("dev");
        assert_eq!(location.kind, ProviderKind::Portable);
        assert!(location.path.is_root());
        assert_eq!(device_id(&location.server).as_deref(), Some("dev"));
        assert_eq!(
            device_place_path("dev"),
            PathBuf::from(location.to_string())
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn opening_a_device_is_unsupported_off_windows() {
        assert!(matches!(open(&server_id("dev")), Err(FsError::Unsupported)));
    }

    #[test]
    fn filetime_keeps_sub_second_ticks() {
        let epoch = FILETIME_UNIX_OFFSET_SECS * FILETIME_TICKS_PER_SEC;
        let later = system_time_of_filetime(epoch + 5_000_000).unwrap();
        assert_eq!(later, UNIX_EPOCH + Duration::from_millis(500));
    }

    #[test]
    fn names_without_a_separator_are_unchanged() {
        assert_eq!(segment_name("DCIM Camera"), "DCIM Camera");
    }

    #[test]
    fn denied_exists_and_unknown_hresults_map_to_their_errors() {
        let map = |code: u32| error_of_hresult(code as i32, "m".into());
        assert!(matches!(map(0x8007_0005), FsError::PermissionDenied));
        assert!(matches!(map(0x8007_00B7), FsError::AlreadyExists));
        assert!(matches!(map(0x8007_0015), FsError::Connection(_)));
        assert!(matches!(map(0x8000_4005), FsError::Protocol(_)));
    }

    #[test]
    fn hresults_map_to_errors() {
        assert!(matches!(
            error_of_hresult(0x8007_0002_u32 as i32, String::new()),
            FsError::NotFound
        ));
        assert!(matches!(
            error_of_hresult(0x8007_048F_u32 as i32, String::new()),
            FsError::Connection(_)
        ));
    }
}
