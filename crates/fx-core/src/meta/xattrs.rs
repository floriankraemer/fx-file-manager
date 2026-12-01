//! Linux and macOS extended attributes, read without following symlinks.

use super::Xattr;
#[cfg(target_os = "linux")]
use super::{RawAcl, parse_posix_acl};
use rustix::fs::{lgetxattr, llistxattr};
use std::path::Path;

/// The kernel's limit for one attribute value and for the list of names.
const LIMIT: usize = 64 * 1024;

fn value(path: &Path, name: &str) -> Option<Vec<u8>> {
    let mut buffer = vec![0; LIMIT];
    let len = lgetxattr(path, name, buffer.as_mut_slice()).ok()?;
    buffer.truncate(len);
    Some(buffer)
}

/// The `user.*` attributes by name; empty when the filesystem has no attributes.
#[cfg(target_os = "linux")]
pub(super) fn user(path: &Path) -> Vec<Xattr> {
    matching(path, |name| name.starts_with("user."))
}

/// Every attribute by name. One longer than the limit, such as a large resource fork, is left out.
#[cfg(target_os = "macos")]
pub(super) fn all(path: &Path) -> Vec<Xattr> {
    matching(path, |_| true)
}

fn matching(path: &Path, keep: impl Fn(&str) -> bool) -> Vec<Xattr> {
    let mut names = vec![0; LIMIT];
    let Ok(len) = llistxattr(path, names.as_mut_slice()) else {
        return Vec::new();
    };
    let mut found: Vec<Xattr> = names[..len]
        .split(|&b| b == 0)
        .filter_map(|name| std::str::from_utf8(name).ok())
        .filter(|name| !name.is_empty() && keep(name))
        .filter_map(|name| {
            Some(Xattr {
                name: name.to_owned(),
                value: value(path, name)?,
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

#[cfg(target_os = "linux")]
pub(super) fn selinux(path: &Path) -> Option<String> {
    let context = value(path, "security.selinux")?;
    let text = String::from_utf8_lossy(&context);
    Some(text.trim_end_matches('\0').to_owned())
}

#[cfg(target_os = "linux")]
pub(super) fn acl(path: &Path) -> Vec<RawAcl> {
    [
        ("system.posix_acl_access", false),
        ("system.posix_acl_default", true),
    ]
    .into_iter()
    .filter_map(|(name, default)| parse_posix_acl(&value(path, name)?, default))
    .flatten()
    .collect()
}
