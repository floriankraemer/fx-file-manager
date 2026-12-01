//! Owner, group, mode and free space on Linux and macOS.

use super::{Identity, Space, UnixMeta};
use std::ffi::{CStr, c_char};
use std::fs::Metadata;
use std::mem::MaybeUninit;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::ptr;

/// Large enough for any ordinary account; groups with many members grow it up to the limit.
const NAME_BUFFER: usize = 1024;
const NAME_BUFFER_LIMIT: usize = 1 << 20;

pub(super) fn describe(meta: &Metadata) -> UnixMeta {
    UnixMeta {
        mode: meta.mode(),
        uid: meta.uid(),
        gid: meta.gid(),
        owner: user_name(meta.uid()),
        group: group_name(meta.gid()),
        inode: meta.ino(),
        links: meta.nlink(),
        block_size: meta.blksize(),
    }
}

pub(super) fn identity() -> Identity {
    let mut gids = vec![rustix::process::getegid().as_raw()];
    // Without the list the effective group alone is still right.
    let others = rustix::process::getgroups().unwrap_or_default();
    gids.extend(others.iter().map(|gid| gid.as_raw()));
    gids.sort_unstable();
    gids.dedup();
    Identity {
        uid: rustix::process::geteuid().as_raw(),
        groups: gids.into_iter().map(|id| (id, group_name(id))).collect(),
    }
}

pub(super) fn space(dir: &Path) -> Option<Space> {
    let stat = rustix::fs::statvfs(dir).ok()?;
    Some(Space {
        free: stat.f_bavail.saturating_mul(stat.f_frsize),
        total: stat.f_blocks.saturating_mul(stat.f_frsize),
    })
}

/// Asks the system's user database, which includes directory services, not just `/etc/passwd`.
pub(super) fn user_name(uid: u32) -> Option<String> {
    lookup(|buffer, len| {
        let mut entry = MaybeUninit::<libc::passwd>::uninit();
        let mut found = ptr::null_mut();
        // SAFETY: every pointer is valid for the call and `len` is the size of `buffer`.
        let code = unsafe { libc::getpwuid_r(uid, entry.as_mut_ptr(), buffer, len, &mut found) };
        // SAFETY: a non-null result points at `entry`, which the call has then filled.
        (
            code,
            unsafe { found.as_ref() }.map(|e| copy_name(e.pw_name)),
        )
    })
}

pub(super) fn group_name(gid: u32) -> Option<String> {
    lookup(|buffer, len| {
        let mut entry = MaybeUninit::<libc::group>::uninit();
        let mut found = ptr::null_mut();
        // SAFETY: every pointer is valid for the call and `len` is the size of `buffer`.
        let code = unsafe { libc::getgrgid_r(gid, entry.as_mut_ptr(), buffer, len, &mut found) };
        // SAFETY: a non-null result points at `entry`, which the call has then filled.
        (
            code,
            unsafe { found.as_ref() }.map(|e| copy_name(e.gr_name)),
        )
    })
}

fn copy_name(name: *const c_char) -> String {
    // SAFETY: only called with the name of a filled entry: NUL-terminated, inside the live buffer.
    unsafe { CStr::from_ptr(name) }
        .to_string_lossy()
        .into_owned()
}

/// Runs a reentrant `get*_r` call, growing its string buffer while it reports `ERANGE`.
fn lookup(call: impl Fn(*mut c_char, usize) -> (i32, Option<String>)) -> Option<String> {
    let mut buffer: Vec<c_char> = vec![0; NAME_BUFFER];
    loop {
        let (code, name) = call(buffer.as_mut_ptr(), buffer.len());
        if code != libc::ERANGE || buffer.len() >= NAME_BUFFER_LIMIT {
            return name;
        }
        buffer.resize(buffer.len() * 2, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn known_ids_have_names_and_unknown_ones_do_not() {
        assert_eq!(user_name(0).as_deref(), Some("root"));
        assert!(group_name(0).is_some_and(|name| !name.is_empty()));
        assert_eq!(user_name(u32::MAX - 7), None);
        assert_eq!(group_name(u32::MAX - 7), None);
    }

    #[test]
    fn the_identity_is_the_effective_user_and_their_groups() {
        let identity = identity();
        let egid = rustix::process::getegid().as_raw();
        assert_eq!(identity.uid, rustix::process::geteuid().as_raw());
        assert!(identity.groups.iter().any(|(id, _)| *id == egid));
        assert!(identity.groups.is_sorted_by(|a, b| a.0 < b.0));
        let named = |(id, name): &(u32, Option<String>)| *name == group_name(*id);
        assert!(identity.groups.iter().all(named));
    }

    #[test]
    fn a_short_buffer_grows_until_the_call_succeeds() {
        let sizes = RefCell::new(Vec::new());
        let name = lookup(|_, len| {
            sizes.borrow_mut().push(len);
            let fits = len >= 4 * NAME_BUFFER;
            let code = if fits { 0 } else { libc::ERANGE };
            (code, fits.then(|| "x".to_owned()))
        });
        assert_eq!(name.as_deref(), Some("x"));
        assert_eq!(*sizes.borrow(), [1024, 2048, 4096]);
    }

    #[test]
    fn growing_stops_at_the_limit_and_other_errors_do_not_retry() {
        let calls = RefCell::new(0);
        let never = lookup(|_, _| {
            *calls.borrow_mut() += 1;
            (libc::ERANGE, None)
        });
        assert_eq!((never, calls.replace(0)), (None, 11));
        let failed = lookup(|_, _| {
            *calls.borrow_mut() += 1;
            (libc::EIO, None)
        });
        assert_eq!((failed, calls.replace(0)), (None, 1));
    }
}
