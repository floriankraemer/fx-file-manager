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

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> RemotePath {
        RemotePath::new(text).unwrap()
    }

    #[test]
    fn prefixes_are_trimmed_and_end_with_one_slash() {
        assert_eq!(normalize_prefix(" /a/b/ "), "a/b/");
        assert_eq!(normalize_prefix("a"), "a/");
        assert_eq!(normalize_prefix(""), "");
        assert_eq!(normalize_prefix(" / "), "");
    }

    #[test]
    fn keys_are_the_prefix_plus_the_relative_path() {
        assert_eq!(raw_key("pre/", &path("/x/y")), "pre/x/y");
        assert_eq!(raw_key("", &path("/x")), "x");
        assert_eq!(raw_key("pre/", &RemotePath::root()), "pre/");
    }

    #[test]
    fn folder_prefixes_end_with_a_slash_except_at_an_empty_root() {
        assert_eq!(dir_prefix("", &RemotePath::root()), "");
        assert_eq!(dir_prefix("", &path("/a")), "a/");
        assert_eq!(dir_prefix("p/", &RemotePath::root()), "p/");
        assert_eq!(dir_prefix("p/", &path("/a/b")), "p/a/b/");
    }

    #[test]
    fn child_names_strip_the_folder_and_a_trailing_slash() {
        assert_eq!(child_name("a/", "a/file.txt").unwrap(), "file.txt");
        assert_eq!(child_name("a/", "a/sub/").unwrap(), "sub");
        assert_eq!(child_name("", "top").unwrap(), "top");
    }

    #[test]
    fn keys_outside_the_folder_are_refused() {
        assert!(
            matches!(child_name("a/", "b/x"), Err(FsError::Protocol(t)) if t.contains("outside"))
        );
    }

    #[test]
    fn keys_that_cannot_be_shown_as_a_name_are_refused() {
        for key in [
            "a/", "a/.", "a/..", "a/x/y", "a/ta\tb", "a/./", "a/../", "a/nl\n",
        ] {
            assert!(child_name("a/", key).is_err(), "{key:?}");
        }
    }

    #[test]
    fn display_aliases_name_their_base() {
        assert_eq!(alias_base("photo (object)"), Some("photo"));
        assert_eq!(alias_base("a b (object)"), Some("a b"));
        assert_eq!(alias_base("(object)"), None);
        assert_eq!(alias_base("photo"), None);
    }

    #[test]
    fn an_empty_alias_base_is_not_an_alias() {
        assert_eq!(alias_base(OBJECT_SUFFIX), None);
    }

    #[test]
    fn copy_sources_are_percent_encoded_except_slashes() {
        assert_eq!(copy_source("b", "a b/ü+x.txt"), "/b/a%20b/%C3%BC%2Bx.txt");
        assert_eq!(copy_source("b", "k-._~/z"), "/b/k-._~/z");
    }
}
