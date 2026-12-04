use super::{Device, DeviceAction, DeviceError, DeviceKind, strip_os_error};
use crate::StorageKind;
use crate::sys::windows::{Handle, open, wide_path};
use std::io;
use std::path::PathBuf;
use std::{mem, ptr};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Parent, CM_Request_Device_EjectW, CR_SUCCESS, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    HDEVINFO, SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW,
};
use windows_sys::Win32::Foundation::{ERROR_CONNECTION_UNAVAIL, ERROR_NO_MORE_ITEMS, NO_ERROR};
use windows_sys::Win32::NetworkManagement::WNet::{
    CONNECT_INTERACTIVE, CONNECT_PROMPT, CONNECT_UPDATE_PROFILE, NETRESOURCEW, RESOURCETYPE_DISK,
    WNetAddConnection2W, WNetCancelConnection2W, WNetGetConnectionW,
};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{
    GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_EJECT_MEDIA, IOCTL_STORAGE_GET_DEVICE_NUMBER,
    STORAGE_DEVICE_NUMBER,
};

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_CDROM: u32 = 5;
const GENERIC_READ: u32 = 0x8000_0000;
/// `winioctl.h`: the device type of disks in `STORAGE_DEVICE_NUMBER`.
const FILE_DEVICE_DISK: u32 = 7;
/// A bound for the enumeration, so a failure that repeats for every index cannot loop for ever.
const MAX_DISK_INTERFACES: u32 = 4096;
const DRIVE_LETTERS: u8 = 26;
/// A and B stay with floppy drives.
const FIRST_FREE_LETTER: u8 = 2;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(super) fn discover() -> Vec<Device> {
    // SAFETY: plain query without arguments.
    let present = unsafe { GetLogicalDrives() };
    (0..DRIVE_LETTERS)
        .filter(|bit| present & (1 << bit) != 0)
        .filter_map(|bit| device_of(char::from(b'A' + bit)))
        .collect()
}

/// Phones and cameras. The shell namespace can stall on a broken extension, so [`discover`] leaves them out.
pub(super) fn portable_devices() -> Vec<Device> {
    crate::portable::list_devices()
        .into_iter()
        .map(|(id, label)| Device {
            path: crate::portable::device_place_path(&id),
            label,
            kind: DeviceKind::Portable,
            source: id,
            offline: false,
        })
        .collect()
}

fn device_of(letter: char) -> Option<Device> {
    let label = format!("{letter}:");
    let path = PathBuf::from(format!("{label}\\"));
    if let Some(link) = network_link(&label) {
        return Some(Device {
            path,
            label,
            kind: DeviceKind::Network,
            source: link.share,
            offline: link.offline,
        });
    }
    let kind = local_kind(&path)?;
    // A card reader without a card, or an empty tray, has nothing to show.
    path.is_dir().then(|| Device {
        path,
        source: label.clone(),
        label,
        kind,
        offline: false,
    })
}

fn local_kind(root: &std::path::Path) -> Option<DeviceKind> {
    let wide_root = wide_path(root);
    // SAFETY: `wide_root` is NUL-terminated.
    let drive_type = unsafe { GetDriveTypeW(wide_root.as_ptr()) };
    match drive_type {
        DRIVE_CDROM => Some(DeviceKind::Optical),
        DRIVE_REMOVABLE => Some(DeviceKind::Removable),
        // USB disks often report a fixed drive; the bus type tells.
        DRIVE_FIXED if crate::sys::native::detect_storage(root) == StorageKind::Removable => {
            Some(DeviceKind::Removable)
        }
        DRIVE_FIXED => Some(DeviceKind::Fixed),
        _ => None,
    }
}

struct Link {
    share: String,
    offline: bool,
}

/// The share behind a mapped drive. A remembered drive that is not connected still names its share.
fn network_link(drive: &str) -> Option<Link> {
    let local = wide(drive);
    let mut remote = [0u16; 1024];
    let mut len = remote.len() as u32;
    // SAFETY: `local` is NUL-terminated; `len` is the capacity of `remote` in UTF-16 units.
    let rc = unsafe { WNetGetConnectionW(local.as_ptr(), remote.as_mut_ptr(), &mut len) };
    if rc != NO_ERROR && rc != ERROR_CONNECTION_UNAVAIL {
        return None;
    }
    let end = remote.iter().position(|&c| c == 0).unwrap_or(remote.len());
    Some(Link {
        share: String::from_utf16_lossy(&remote[..end]),
        offline: rc == ERROR_CONNECTION_UNAVAIL,
    })
}

pub(super) fn run(device: &Device, action: DeviceAction) -> Result<(), DeviceError> {
    match action {
        DeviceAction::SafelyRemove => safely_remove(&device.label),
        DeviceAction::Eject => eject_media(&device.label),
        DeviceAction::Disconnect => disconnect(&device.label),
        DeviceAction::Reconnect => reconnect(device),
        DeviceAction::Unmount => Err(DeviceError::new("this device does not offer that")),
    }
}

fn open_volume(drive: &str, access: u32) -> Result<Handle, DeviceError> {
    Ok(open(&wide(&format!(r"\\.\{drive}")), access)?)
}

fn eject_media(drive: &str) -> Result<(), DeviceError> {
    let volume = open_volume(drive, GENERIC_READ)?;
    let mut returned = 0u32;
    // SAFETY: the control code takes no buffers.
    let ok = unsafe {
        DeviceIoControl(
            volume.0,
            IOCTL_STORAGE_EJECT_MEDIA,
            ptr::null(),
            0,
            ptr::null_mut(),
            0,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

fn disk_number(handle: &Handle) -> Option<(u32, u32)> {
    // SAFETY: all-zero is a valid value of this plain struct.
    let mut number: STORAGE_DEVICE_NUMBER = unsafe { mem::zeroed() };
    let mut returned = 0u32;
    // SAFETY: the output buffer is `number`, of the size passed.
    let ok = unsafe {
        DeviceIoControl(
            handle.0,
            IOCTL_STORAGE_GET_DEVICE_NUMBER,
            ptr::null(),
            0,
            ptr::from_mut(&mut number).cast(),
            mem::size_of::<STORAGE_DEVICE_NUMBER>() as u32,
            &mut returned,
            ptr::null_mut(),
        )
    };
    (ok != 0).then_some((number.DeviceType, number.DeviceNumber))
}

/// The device tree node of the disk under `drive`, found by matching disk numbers.
struct DiskSet(HDEVINFO);

impl Drop for DiskSet {
    fn drop(&mut self) {
        // SAFETY: the set came from SetupDiGetClassDevsW and is destroyed once.
        unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

fn disk_set() -> Result<DiskSet, DeviceError> {
    // SAFETY: the class GUID is a constant; the other arguments are null as documented.
    let set = unsafe {
        SetupDiGetClassDevsW(
            &GUID_DEVINTERFACE_DISK,
            ptr::null(),
            ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    };
    if set == -1 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(DiskSet(set))
}

enum Probe {
    Disk(Vec<u16>, u32),
    /// This interface failed; the next one may be fine.
    Skip,
    End,
}

/// Device path and device node of the disk interface number `index`.
fn disk_interface(set: &DiskSet, index: u32) -> Probe {
    // SAFETY: all-zero is valid for these plain structs; `cbSize` is set before use as the API requires.
    let mut interface: SP_DEVICE_INTERFACE_DATA = unsafe { mem::zeroed() };
    interface.cbSize = mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
    // SAFETY: `interface` is initialised as above.
    let found = unsafe {
        SetupDiEnumDeviceInterfaces(
            set.0,
            ptr::null(),
            &GUID_DEVINTERFACE_DISK,
            index,
            &mut interface,
        )
    };
    if found == 0 {
        return end_or_skip(io::Error::last_os_error());
    }
    match interface_detail(set, &interface) {
        Some((path, node)) => Probe::Disk(path, node),
        None => Probe::Skip,
    }
}

fn end_or_skip(err: io::Error) -> Probe {
    if err.raw_os_error() == Some(ERROR_NO_MORE_ITEMS as i32) {
        return Probe::End;
    }
    Probe::Skip
}

fn interface_detail(
    set: &DiskSet,
    interface: &SP_DEVICE_INTERFACE_DATA,
) -> Option<(Vec<u16>, u32)> {
    let mut size = 0u32;
    // SAFETY: the first call only reports the buffer size it needs.
    unsafe {
        SetupDiGetDeviceInterfaceDetailW(
            set.0,
            interface,
            ptr::null_mut(),
            0,
            &mut size,
            ptr::null_mut(),
        )
    };
    // A `u64` buffer keeps the header 8-byte aligned.
    let mut buffer = vec![0u64; (size as usize).div_ceil(8).max(1)];
    let detail = buffer
        .as_mut_ptr()
        .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
    // SAFETY: `detail` points to a zeroed buffer of at least `size` bytes.
    unsafe { (*detail).cbSize = mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 };
    // SAFETY: all-zero is valid for this plain struct.
    let mut node: SP_DEVINFO_DATA = unsafe { mem::zeroed() };
    node.cbSize = mem::size_of::<SP_DEVINFO_DATA>() as u32;
    // SAFETY: the buffer is `size` bytes and `node` is initialised.
    let ok = unsafe {
        SetupDiGetDeviceInterfaceDetailW(set.0, interface, detail, size, ptr::null_mut(), &mut node)
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: the API wrote a NUL-terminated path starting at `DevicePath`.
    let path = unsafe { wide_until_nul(ptr::addr_of!((*detail).DevicePath).cast()) };
    Some((path, node.DevInst))
}

/// # Safety
/// `start` must point to a NUL-terminated UTF-16 string.
unsafe fn wide_until_nul(start: *const u16) -> Vec<u16> {
    let mut text = Vec::new();
    let mut at = start;
    // SAFETY: the caller guarantees the terminator, so every read stays inside the string.
    unsafe {
        while *at != 0 {
            text.push(*at);
            at = at.add(1);
        }
    }
    text.push(0);
    text
}

fn disk_node(number: (u32, u32)) -> Result<u32, DeviceError> {
    let set = disk_set()?;
    for index in 0..MAX_DISK_INTERFACES {
        match disk_interface(&set, index) {
            Probe::End => break,
            Probe::Disk(path, node) if has_number(&path, number) => return Ok(node),
            Probe::Disk(..) | Probe::Skip => {}
        }
    }
    Err(DeviceError::new("the drive is not a removable disk"))
}

fn has_number(path: &[u16], number: (u32, u32)) -> bool {
    open(path, 0)
        .ok()
        .and_then(|handle| disk_number(&handle))
        .is_some_and(|found| found == number)
}

/// Asks the plug and play manager to stop the USB device that carries the drive, like the tray icon does.
fn safely_remove(drive: &str) -> Result<(), DeviceError> {
    let volume = open_volume(drive, 0)?;
    let number = disk_number(&volume).ok_or_else(io::Error::last_os_error)?;
    drop(volume);
    if number.0 != FILE_DEVICE_DISK {
        return Err(DeviceError::new("the drive is not a disk"));
    }
    let node = disk_node(number)?;
    let mut parent = 0u32;
    // SAFETY: `parent` receives the parent's device node.
    if unsafe { CM_Get_Parent(&mut parent, node, 0) } != CR_SUCCESS {
        return Err(DeviceError::new("the disk has no device to remove"));
    }
    request_eject(parent)
}

fn request_eject(node: u32) -> Result<(), DeviceError> {
    let mut veto = 0i32;
    let mut name = [0u16; 260];
    // SAFETY: `name` has the capacity passed; `veto` receives the reason.
    let result = unsafe {
        CM_Request_Device_EjectW(node, &mut veto, name.as_mut_ptr(), name.len() as u32, 0)
    };
    if result == CR_SUCCESS {
        return Ok(());
    }
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    let blocker = String::from_utf16_lossy(&name[..end]);
    Err(DeviceError::new(veto_reason(veto, &blocker)))
}

/// Why Windows refused to stop a device, from the veto type and the name of what objected.
pub(super) fn veto_reason(veto: i32, blocker: &str) -> String {
    let cause = match veto {
        2 => "a program is still closing files on it",
        3 => "a program is still using it",
        4 => "a service is still using it",
        5 => "files on it are still open",
        6 | 7 => "a driver refuses to release it",
        9 => "there is not enough power to remove it",
        12 => "you need administrator rights to remove it",
        _ => "Windows refuses to remove it",
    };
    if blocker.is_empty() {
        cause.to_owned()
    } else {
        format!("{cause} ({blocker})")
    }
}

fn disconnect(drive: &str) -> Result<(), DeviceError> {
    let local = wide(drive);
    // SAFETY: `local` is NUL-terminated.
    let rc = unsafe { WNetCancelConnection2W(local.as_ptr(), CONNECT_UPDATE_PROFILE, 0) };
    win32(rc)
}

fn reconnect(device: &Device) -> Result<(), DeviceError> {
    connect(&device.source, Some(&device.label), 0)
}

fn win32(code: u32) -> Result<(), DeviceError> {
    if code == NO_ERROR {
        return Ok(());
    }
    let reason = io::Error::from_raw_os_error(code as i32).to_string();
    Err(DeviceError::new(strip_os_error(&reason)))
}

/// `flags` are `CONNECT_*`; `drive` is `"Z:"` or none for a connection without a letter.
fn connect(share: &str, drive: Option<&str>, flags: u32) -> Result<(), DeviceError> {
    let mut remote = wide(share);
    let mut local = drive.map(wide);
    let resource = NETRESOURCEW {
        dwType: RESOURCETYPE_DISK,
        lpLocalName: local.as_mut().map_or(ptr::null_mut(), |l| l.as_mut_ptr()),
        lpRemoteName: remote.as_mut_ptr(),
        ..Default::default()
    };
    // SAFETY: the resource points at NUL-terminated buffers that outlive the call; no credentials are passed.
    let rc = unsafe { WNetAddConnection2W(&resource, ptr::null(), ptr::null(), flags) };
    win32(rc)
}

/// What the "Connect network folder" dialog collects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkFolder {
    /// `\\server\share`, as [`normalize_share`](super::normalize_share) makes it.
    pub share: String,
    pub drive: Option<char>,
    /// Connect again at sign-in.
    pub reconnect_at_sign_in: bool,
    /// Ask for a user name and password instead of using the signed-in account.
    pub other_credentials: bool,
}

/// Connects the share and returns the folder to open: the drive root, or the share itself without a letter.
pub fn connect_network_folder(folder: &NetworkFolder) -> Result<PathBuf, DeviceError> {
    let drive = folder
        .drive
        .map(|letter| format!("{}:", letter.to_ascii_uppercase()));
    connect(&folder.share, drive.as_deref(), connect_flags(folder))?;
    Ok(PathBuf::from(match drive {
        Some(drive) => format!("{drive}\\"),
        None => folder.share.clone(),
    }))
}

fn connect_flags(folder: &NetworkFolder) -> u32 {
    let mut flags = 0;
    if folder.reconnect_at_sign_in {
        flags |= CONNECT_UPDATE_PROFILE;
    }
    if folder.other_credentials {
        flags |= CONNECT_INTERACTIVE | CONNECT_PROMPT;
    }
    flags
}

/// Drive letters from C to Z that no drive uses, in order.
pub fn free_drive_letters() -> Vec<char> {
    // SAFETY: plain query without arguments.
    letters_not_in(unsafe { GetLogicalDrives() })
}

pub(super) fn letters_not_in(used: u32) -> Vec<char> {
    (FIRST_FREE_LETTER..DRIVE_LETTERS)
        .filter(|bit| used & (1 << bit) == 0)
        .map(|bit| char::from(b'A' + bit))
        .collect()
}
