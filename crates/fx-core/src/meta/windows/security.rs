//! Owner and access list. The list crosses the boundary as bytes; [`Dacl`] reads and writes them.

use super::{checked, narrow, open, wide};
use crate::meta::{Account, Dacl, Security, Sid};
use std::ffi::c_void;
use std::path::Path;
use std::{io, mem, ptr, slice};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    FreeInheritedFromArray, GetInheritanceSourceW, GetNamedSecurityInfoW, INHERITED_FROMW,
    SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GENERIC_MAPPING, GetLengthSid, GetSecurityDescriptorControl,
    LookupAccountNameW, LookupAccountSidW, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_DACL_PROTECTED,
    UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ALL_ACCESS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE, WRITE_DAC,
};

/// A security descriptor allocated by the system; `owner` and `acl` point into it.
struct Descriptor {
    raw: PSECURITY_DESCRIPTOR,
    owner: PSID,
    acl: *mut ACL,
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: `raw` was allocated by GetNamedSecurityInfoW and is freed exactly once.
        unsafe { LocalFree(self.raw) };
    }
}

fn status(code: u32) -> io::Result<()> {
    match code {
        ERROR_SUCCESS => Ok(()),
        _ => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

impl Descriptor {
    fn read(path: &Path) -> io::Result<Self> {
        let path = crate::sys::windows::wide_path(path);
        let mut found = Self {
            raw: ptr::null_mut(),
            owner: ptr::null_mut(),
            acl: ptr::null_mut(),
        };
        // SAFETY: `path` is NUL-terminated, the requested outputs are valid, the others null.
        status(unsafe {
            GetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut found.owner,
                ptr::null_mut(),
                &mut found.acl,
                ptr::null_mut(),
                &mut found.raw,
            )
        })?;
        Ok(found)
    }

    /// `None` for a missing list; a list that cannot be parsed is an error.
    fn dacl(&self) -> io::Result<Option<Dacl>> {
        if self.acl.is_null() {
            return Ok(None);
        }
        // SAFETY: `acl` points into the live descriptor; `AclSize` is its whole length.
        let bytes = unsafe {
            let size = usize::from((*self.acl).AclSize);
            slice::from_raw_parts(self.acl.cast::<u8>(), size)
        };
        let dacl = Dacl::parse(bytes).ok_or(io::ErrorKind::InvalidData)?;
        Ok(Some(dacl))
    }

    fn protected(&self) -> io::Result<bool> {
        let (mut control, mut revision) = (0, 0);
        // SAFETY: `raw` is a valid descriptor and both outputs are valid.
        checked(unsafe { GetSecurityDescriptorControl(self.raw, &mut control, &mut revision) })?;
        Ok(control & SE_DACL_PROTECTED != 0)
    }

    fn owner(&self) -> Option<Sid> {
        if self.owner.is_null() {
            return None;
        }
        // SAFETY: `owner` is a valid SID inside the descriptor; its length bounds the slice.
        let bytes = unsafe {
            let len = GetLengthSid(self.owner) as usize;
            slice::from_raw_parts(self.owner.cast::<u8>(), len)
        };
        Sid::from_bytes(bytes)
    }

    /// For each entry the ancestor it is inherited from.
    fn sources(&self, path: &Path, count: usize, folder: bool) -> Vec<Option<String>> {
        let path = wide(path);
        let mapping = GENERIC_MAPPING {
            GenericRead: FILE_GENERIC_READ,
            GenericWrite: FILE_GENERIC_WRITE,
            GenericExecute: FILE_GENERIC_EXECUTE,
            GenericAll: FILE_ALL_ACCESS,
        };
        let empty = INHERITED_FROMW {
            GenerationGap: 0,
            AncestorName: ptr::null_mut(),
        };
        let mut found = vec![empty; count];
        // SAFETY: `path` is NUL-terminated, `acl` is live and `found` has one slot per entry.
        let code = unsafe {
            GetInheritanceSourceW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                i32::from(folder),
                ptr::null(),
                0,
                self.acl,
                ptr::null(),
                &mapping,
                found.as_mut_ptr(),
            )
        };
        if code != ERROR_SUCCESS {
            return vec![None; count];
        }
        let names = found.iter().map(|from| text_at(from.AncestorName));
        let names = names.collect();
        // SAFETY: the array was filled by GetInheritanceSourceW and its names are freed once.
        unsafe { FreeInheritedFromArray(found.as_ptr(), count as u16, ptr::null()) };
        names
    }
}

/// Copies a NUL-terminated string the system returned.
fn text_at(text: *const u16) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: the system terminates the string; reading stops at the NUL.
    let units = unsafe {
        let len = (0..).take_while(|&at| *text.add(at) != 0).count();
        slice::from_raw_parts(text, len)
    };
    Some(String::from_utf16_lossy(units))
}

/// `DOMAIN\name`, or the SID as text.
fn name_of(sid: &Sid) -> String {
    // A SID needs 4-byte alignment.
    let mut aligned = vec![0u32; sid.as_bytes().len().div_ceil(4)];
    // SAFETY: `aligned` is at least as long as the bytes copied into it.
    unsafe {
        ptr::copy_nonoverlapping(
            sid.as_bytes().as_ptr(),
            aligned.as_mut_ptr().cast(),
            sid.as_bytes().len(),
        );
    }
    let (mut name, mut domain) = ([0u16; 257], [0u16; 257]);
    let (mut name_len, mut domain_len) = (name.len() as u32, domain.len() as u32);
    let mut usage = 0;
    // SAFETY: the SID is valid and aligned; both buffers hold the lengths passed.
    let ok = unsafe {
        LookupAccountSidW(
            ptr::null(),
            aligned.as_mut_ptr().cast::<c_void>(),
            name.as_mut_ptr(),
            &mut name_len,
            domain.as_mut_ptr(),
            &mut domain_len,
            &mut usage,
        )
    };
    match (ok, narrow(&domain), narrow(&name)) {
        (0, ..) => sid.to_string(),
        (_, domain, name) if domain.is_empty() => name,
        (_, domain, name) => format!("{domain}\\{name}"),
    }
}

fn account(sid: Sid) -> Account {
    let name = name_of(&sid);
    Account { sid, name }
}

pub(in crate::meta) fn lookup_account(name: &str) -> io::Result<Account> {
    let name = wide(name);
    // 68 bytes is the largest SID there is.
    let mut sid = [0u32; 17];
    let mut sid_len = mem::size_of_val(&sid) as u32;
    let mut domain = [0u16; 257];
    let mut domain_len = domain.len() as u32;
    let mut usage = 0;
    // SAFETY: `name` is NUL-terminated and every buffer holds the length passed.
    checked(unsafe {
        LookupAccountNameW(
            ptr::null(),
            name.as_ptr(),
            sid.as_mut_ptr().cast(),
            &mut sid_len,
            domain.as_mut_ptr(),
            &mut domain_len,
            &mut usage,
        )
    })?;
    // SAFETY: the call wrote `sid_len` bytes, which fit in `sid`.
    let bytes = unsafe { slice::from_raw_parts(sid.as_ptr().cast::<u8>(), sid_len as usize) };
    let sid = Sid::from_bytes(bytes).ok_or(io::ErrorKind::InvalidData)?;
    Ok(account(sid))
}

/// `None` when the permissions may not be read.
pub(super) fn read(path: &Path, folder: bool) -> Option<Security> {
    let descriptor = Descriptor::read(path).ok()?;
    let dacl = descriptor.dacl().ok()?;
    let accounts = dacl.as_ref().map(Dacl::accounts).unwrap_or_default();
    let sources = dacl
        .as_ref()
        .map(|dacl| descriptor.sources(path, dacl.aces.len(), folder))
        .unwrap_or_default();
    Some(Security {
        owner: descriptor.owner().map(account),
        accounts: accounts.into_iter().map(account).collect(),
        dacl,
        sources,
        writable: open(path, WRITE_DAC).is_ok(),
    })
}

pub(super) fn dacl(path: &Path) -> io::Result<(Option<Dacl>, bool)> {
    let descriptor = Descriptor::read(path)?;
    Ok((descriptor.dacl()?, descriptor.protected()?))
}

/// Writes the list. Windows hands inheritable entries down to the content of a folder.
// ponytail: written by name, so a link swapped in after the caller's check would be followed
// (with the user's own rights only); use SetSecurityInfo on a no-follow handle if that matters.
pub(super) fn set_dacl(path: &Path, dacl: &Dacl, protected: bool) -> io::Result<()> {
    let bytes = dacl.to_bytes().ok_or(io::ErrorKind::InvalidInput)?;
    // An ACL needs 4-byte alignment; its length is a multiple of 4.
    let (words, _) = bytes.as_chunks::<4>();
    let aligned: Vec<u32> = words.iter().copied().map(u32::from_ne_bytes).collect();
    let inheritance = match protected {
        true => PROTECTED_DACL_SECURITY_INFORMATION,
        false => UNPROTECTED_DACL_SECURITY_INFORMATION,
    };
    let path = crate::sys::windows::wide_path(path);
    // SAFETY: `path` is NUL-terminated and `aligned` holds a complete ACL.
    status(unsafe {
        SetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | inheritance,
            ptr::null_mut(),
            ptr::null_mut(),
            aligned.as_ptr().cast(),
            ptr::null(),
        )
    })
}
