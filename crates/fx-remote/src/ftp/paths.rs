//! Mapping between [`RemotePath`]s and the strings sent to the server.

use fx_core::{FsError, FsResult, RemotePath};

/// The folder that `/` of the file system stands for: the configured root, resolved against the login folder.
pub(super) fn resolve_base(root: &str, login_dir: &str) -> FsResult<String> {
    let root = root.trim();
    let combined = match root {
        "" => login_dir.to_owned(),
        absolute if absolute.starts_with('/') => absolute.to_owned(),
        relative => format!("{login_dir}/{relative}"),
    };
    RemotePath::new(&combined)
        .map(|path| path.as_str().to_owned())
        .map_err(|e| FsError::Protocol(format!("unusable server folder: {e}")))
}

pub(super) fn server_path(base: &str, path: &RemotePath) -> String {
    match (path.is_root(), base) {
        (true, _) => base.to_owned(),
        (false, "/") => path.as_str().to_owned(),
        (false, _) => format!("{base}{}", path.as_str()),
    }
}

pub(super) fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        return format!("{dir}{name}");
    }
    format!("{dir}/{name}")
}

/// Splits a server path into its folder and last segment.
pub(super) fn split(path: &str) -> (&str, &str) {
    match path.rsplit_once('/') {
        Some(("", name)) => ("/", name),
        Some((parent, name)) => (parent, name),
        None => (".", path),
    }
}

const MAX_NAME_BYTES: usize = 255;

/// A hidden sibling of `name` to upload into before the file is published under its real name.
/// Stays within the 255 bytes most servers allow for one name, however long `name` is.
pub(super) fn temp_name(name: &str, nonce: u64) -> String {
    let affixes = format!(".fx-{nonce:x}.part");
    let room = MAX_NAME_BYTES - 1 - affixes.len();
    let kept = name.floor_char_boundary(room);
    format!(".{}{affixes}", &name[..kept])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> RemotePath {
        RemotePath::new(text).unwrap()
    }

    #[test]
    fn a_blank_root_is_the_login_folder() {
        assert_eq!(resolve_base("", "/home/u").unwrap(), "/home/u");
        assert_eq!(resolve_base("  ", "/home/u").unwrap(), "/home/u");
    }

    #[test]
    fn an_absolute_root_ignores_the_login_folder() {
        assert_eq!(resolve_base("/srv/ftp/", "/home/u").unwrap(), "/srv/ftp");
    }

    #[test]
    fn a_relative_root_is_resolved_against_the_login_folder() {
        assert_eq!(resolve_base("data", "/home/u").unwrap(), "/home/u/data");
        assert_eq!(resolve_base("data", "/").unwrap(), "/data");
        assert_eq!(resolve_base("../x", "/home/u").unwrap(), "/home/x");
    }

    #[test]
    fn a_root_that_leaves_the_file_system_is_refused() {
        assert!(
            matches!(resolve_base("../../../x", "/a"), Err(FsError::Protocol(t)) if t.contains("unusable"))
        );
    }

    #[test]
    fn server_paths_hang_below_the_base() {
        assert_eq!(server_path("/srv", &RemotePath::root()), "/srv");
        assert_eq!(server_path("/srv", &path("/a/b")), "/srv/a/b");
        assert_eq!(server_path("/", &path("/a/b")), "/a/b");
        assert_eq!(server_path("/", &RemotePath::root()), "/");
    }

    #[test]
    fn join_adds_one_slash() {
        assert_eq!(join("/a", "b"), "/a/b");
        assert_eq!(join("/", "b"), "/b");
        assert_eq!(join("/a/", "b"), "/a/b");
    }

    #[test]
    fn split_returns_folder_and_name() {
        assert_eq!(split("/a/b"), ("/a", "b"));
        assert_eq!(split("/x"), ("/", "x"));
        assert_eq!(split("x"), (".", "x"));
    }

    #[test]
    fn a_short_temp_name_is_wrapped_unchanged() {
        assert_eq!(temp_name("a.txt", 0xff), ".a.txt.fx-ff.part");
    }

    #[test]
    fn temp_names_stay_within_255_bytes() {
        for name in [
            "a".repeat(300),
            "é".repeat(200),
            "漢".repeat(150),
            "😀".repeat(100),
        ] {
            let temp = temp_name(&name, u64::MAX);
            assert!(
                temp.len() <= MAX_NAME_BYTES,
                "{} bytes for {:?}",
                temp.len(),
                &name[..4]
            );
            assert!(temp.starts_with('.') && temp.ends_with(".part"));
            assert!(!temp.contains('\u{FFFD}'));
        }
    }

    #[test]
    fn a_name_that_exactly_fits_is_not_shortened_needlessly() {
        let affix_len = format!(".fx-{:x}.part", 1).len();
        let name = "n".repeat(MAX_NAME_BYTES - 1 - affix_len);
        assert_eq!(temp_name(&name, 1).len(), MAX_NAME_BYTES);
    }
}
