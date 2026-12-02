//! Transport on Windows: a named pipe that only its owner and the system can open.

use crate::settings::config_dir;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle, RawHandle};
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{
    ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

pub type Stream = File;

const LOCK: &str = "instance.lock";
const BUFFER: u32 = 4096;
/// Full access for the owner and the system, nobody else.
const ACCESS: &str = "D:P(A;;GA;;;OW)(A;;GA;;;SY)";

#[derive(Clone, Debug)]
pub struct Address {
    pipe: String,
    /// Replaces the lock in the config directory; tests only.
    lock: Option<PathBuf>,
}

impl Address {
    pub fn of_user() -> Option<Self> {
        let user = std::env::var("USERNAME").ok()?;
        let safe: String = user
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        let pipe = format!(r"\\.\pipe\fx-instance-{safe}");
        Some(Self { pipe, lock: None })
    }

    pub fn lock_path(&self) -> PathBuf {
        let default = || config_dir().unwrap_or_default().join("fx").join(LOCK);
        self.lock.clone().unwrap_or_else(default)
    }

    /// A pipe and lock location of its own for a test, named after the temporary directory.
    #[cfg(test)]
    pub fn for_test(dir: &std::path::Path) -> Self {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        Self {
            pipe: format!(r"\\.\pipe\fx-test-{name}"),
            lock: Some(dir.join(LOCK)),
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

pub struct Listener {
    name: Vec<u16>,
    waiting: Option<OwnedHandle>,
}

impl Listener {
    /// Fails when another process already owns the pipe name.
    pub fn bind(address: &Address) -> io::Result<Self> {
        let name = wide(&address.pipe);
        let waiting = Some(create_instance(&name, true)?);
        Ok(Self { name, waiting })
    }

    /// A fresh instance is made before this one is handed out, so there is always one to connect to.
    pub fn accept(&mut self) -> io::Result<Stream> {
        let ready = match self.waiting.take() {
            Some(handle) => handle,
            None => create_instance(&self.name, false)?,
        };
        self.waiting = Some(create_instance(&self.name, false)?);
        connect_client(&ready)?;
        Ok(File::from(ready))
    }
}

fn create_instance(name: &[u16], first: bool) -> io::Result<OwnedHandle> {
    let mut descriptor = std::ptr::null_mut();
    let sddl = wide(ACCESS);
    // SAFETY: `sddl` is NUL-terminated and `descriptor` receives a LocalAlloc'd block freed below.
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    if converted == 0 {
        return Err(io::Error::last_os_error());
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let open = PIPE_ACCESS_DUPLEX
        | if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
    let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    // SAFETY: `name` is NUL-terminated and `attributes` outlives the call.
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            open,
            mode,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            &attributes,
        )
    };
    let created = io::Error::last_os_error();
    // SAFETY: `descriptor` came from the conversion above and is not used again.
    unsafe { LocalFree(descriptor as _) };
    if handle == INVALID_HANDLE_VALUE {
        return Err(created);
    }
    // SAFETY: a valid handle that nothing else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) })
}

fn connect_client(pipe: &OwnedHandle) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    // SAFETY: `pipe` is a valid pipe handle opened without overlapped I/O.
    let connected = unsafe { ConnectNamedPipe(pipe.as_raw_handle() as _, std::ptr::null_mut()) };
    // A client that connected before this call is just as good.
    if connected != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED {
        return Ok(());
    }
    Err(io::Error::last_os_error())
}

pub fn connect(address: &Address) -> io::Result<Stream> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(&address.pipe)
}

/// Waits until the client has read what was written; closing sooner would drop it.
pub fn finish(stream: &mut Stream) {
    let _ = stream.sync_all();
}
