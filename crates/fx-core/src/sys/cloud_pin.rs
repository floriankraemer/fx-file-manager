//! Asking a Windows sync provider to keep or free a file.

use crate::cloud::CloudPin;

/// Asks the sync provider to keep or free `path`. Fails with the reason the provider or Windows gave.
#[cfg(windows)]
pub fn set_pin(path: &std::path::Path, pin: CloudPin) -> std::io::Result<()> {
    use super::windows::wide_path;
    use crate::cloud::pinned_attributes;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileAttributesW, INVALID_FILE_ATTRIBUTES, SetFileAttributesW,
    };
    let wide = wide_path(path);
    // SAFETY: `wide` is NUL-terminated.
    let current = unsafe { GetFileAttributesW(wide.as_ptr()) };
    if current == INVALID_FILE_ATTRIBUTES {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `wide` is NUL-terminated.
    let done = unsafe { SetFileAttributesW(wide.as_ptr(), pinned_attributes(current, pin)) };
    if done == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_pin(_path: &std::path::Path, _pin: CloudPin) -> std::io::Result<()> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}
