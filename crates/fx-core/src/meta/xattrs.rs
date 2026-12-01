//! Linux extended attributes, read without following symlinks.

use super::{RawAcl, Xattr, parse_posix_acl};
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
pub(super) fn user(path: &Path) -> Vec<Xattr> {
    let mut names = vec![0; LIMIT];
    let Ok(len) = llistxattr(path, names.as_mut_slice()) else {
        return Vec::new();
    };
    let mut found: Vec<Xattr> = names[..len]
        .split(|&b| b == 0)
        .filter_map(|name| std::str::from_utf8(name).ok())
        .filter(|name| name.starts_with("user."))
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

pub(super) fn selinux(path: &Path) -> Option<String> {
    let context = value(path, "security.selinux")?;
    let text = String::from_utf8_lossy(&context);
    Some(text.trim_end_matches('\0').to_owned())
}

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
