//! Mapping between folder paths and object keys. Pure, no I/O.

use fx_core::{FsError, FsResult, RemotePath};

/// Shown after the name of an object that shares its name with a folder.
pub(super) const OBJECT_SUFFIX: &str = " (object)";

/// The largest object a single PUT or CopyObject can make.
pub(super) const MAX_SINGLE_REQUEST: u64 = 5 * 1024 * 1024 * 1024;

/// The configured starting prefix as it prefixes every key: empty, or segments ending in a slash.
pub(super) fn normalize_prefix(prefix: &str) -> String {
    let trimmed = prefix.trim().trim_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    format!("{trimmed}/")
}

pub(super) fn raw_key(root: &str, path: &RemotePath) -> String {
    format!("{root}{}", path.as_str().trim_start_matches('/'))
}

/// The key prefix that holds the children of a folder.
pub(super) fn dir_prefix(root: &str, path: &RemotePath) -> String {
    let key = raw_key(root, path);
    if key.is_empty() || key.ends_with('/') {
        return key;
    }
    format!("{key}/")
}

fn check_name(name: &str) -> FsResult<()> {
    let usable = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.chars().any(char::is_control);
    if usable {
        return Ok(());
    }
    Err(FsError::Protocol(format!(
        "the bucket holds a key that cannot be shown as a name: {name:?}"
    )))
}

/// The name of a key or common prefix directly below `dir`, validated.
pub(super) fn child_name<'a>(dir: &str, key: &'a str) -> FsResult<&'a str> {
    let rest = key.strip_prefix(dir).ok_or_else(|| {
        FsError::Protocol(format!("the server listed {key:?} outside of {dir:?}"))
    })?;
    let name = rest.strip_suffix('/').unwrap_or(rest);
    check_name(name)?;
    Ok(name)
}

/// The real name behind a display alias such as `photo (object)`.
pub(super) fn alias_base(name: &str) -> Option<&str> {
    name.strip_suffix(OBJECT_SUFFIX)
        .filter(|base| !base.is_empty())
}

/// The value of `x-amz-copy-source` for an object of this bucket.
pub(super) fn copy_source(bucket: &str, key: &str) -> String {
    let mut out = format!("/{bucket}/");
    for byte in key.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
