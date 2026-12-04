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
