//! Reads the extended access control list through the macOS ACL calls.

use super::{AclRow, parse_macos_acl};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

const ACL_TYPE_EXTENDED: c_int = 0x100;

unsafe extern "C" {
    fn acl_get_link_np(path: *const c_char, kind: c_int) -> *mut c_void;
    fn acl_to_text(acl: *mut c_void, length: *mut isize) -> *mut c_char;
    fn acl_free(object: *mut c_void) -> c_int;
}

/// Empty when there is no list or it cannot be read. A symlink's own list is read.
pub(super) fn read(path: &Path) -> Vec<AclRow> {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return Vec::new();
    };
    // SAFETY: `path` is NUL-terminated and outlives the call.
    let acl = unsafe { acl_get_link_np(path.as_ptr(), ACL_TYPE_EXTENDED) };
    if acl.is_null() {
        return Vec::new();
    }
    // SAFETY: `acl` is the live list returned above; the length is not wanted.
    let text = unsafe { acl_to_text(acl, ptr::null_mut()) };
    let rows = if text.is_null() {
        Vec::new()
    } else {
        // SAFETY: a non-null result is a NUL-terminated string owned until `acl_free`.
        let rows = parse_macos_acl(&unsafe { CStr::from_ptr(text) }.to_string_lossy());
        // SAFETY: `text` came from `acl_to_text` and is not used again.
        unsafe { acl_free(text.cast()) };
        rows
    };
    // SAFETY: `acl` came from `acl_get_link_np` and is not used again.
    unsafe { acl_free(acl) };
    rows
}
