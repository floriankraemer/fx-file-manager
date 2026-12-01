//! The dialogs of the system itself.

use std::io;
use std::path::Path;

/// Opens the Windows security page of `path`, from which "Advanced" is reachable.
#[cfg(windows)]
pub(super) fn show_security(path: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use windows_sys::Win32::UI::Shell::{SHOP_FILEPATH, SHObjectProperties};

    let wide = |text: &std::ffi::OsStr| -> Vec<u16> { text.encode_wide().chain([0]).collect() };
    let path = wide(path.as_os_str());
    // The page is chosen by its title, which Windows translates.
    let page = wide(crate::t("props.tab.security").as_ref());
    // SAFETY: both strings are NUL-terminated and copied by the shell before it returns.
    let shown = unsafe {
        SHObjectProperties(
            ptr::null_mut(),
            SHOP_FILEPATH as u32,
            path.as_ptr(),
            page.as_ptr(),
        )
    };
    match shown {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

#[cfg(not(windows))]
pub(super) fn show_security(_path: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
