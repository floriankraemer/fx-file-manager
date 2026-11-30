//! Where a path lies relative to archives, which are browsed as read-only folders.

use fx_core::{ArchiveFormat, ListOptions, list_dir, split_archive_path};
use std::ffi::OsString;
use std::path::Path;

/// An entry that only exists inside an archive. The archive file itself is an ordinary file.
pub(crate) fn inside_archive(path: &Path) -> bool {
    split_archive_path(path).is_some_and(|(_, inner)| !inner.as_os_str().is_empty())
}

/// A folder that is an archive or lies in one, so nothing can be written into it.
pub(crate) fn is_archive_folder(path: &Path) -> bool {
    split_archive_path(path).is_some()
}

/// Whether a tab can show `path`. Touches the disk: call off the UI thread.
pub(crate) fn is_browsable(path: &Path) -> bool {
    if path.is_dir() {
        return true;
    }
    let names_only = ListOptions {
        metadata: false,
        sort: false,
        ..ListOptions::default()
    };
    is_archive_folder(path) && list_dir(path, &names_only).is_ok()
}

/// The folder "Extract to" creates: the archive's name without `.zip`, `.tar.gz` and the like.
pub fn archive_folder_name(archive: &Path) -> OsString {
    let stem = Path::new(archive.file_stem().unwrap_or(archive.as_os_str()));
    let double = stem
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("tar"));
    let stem = match stem.file_stem() {
        Some(inner) if double => inner,
        _ => stem.as_os_str(),
    };
    stem.to_os_string()
}

/// `stem` plus the usual extension of `format`.
pub fn archive_file_name(stem: &str, format: ArchiveFormat) -> String {
    format!("{stem}.{}", format.extension())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_drop_and_add_the_archive_extension() {
        for (archive, folder) in [
            ("a.zip", "a"),
            ("a.tar", "a"),
            ("/x/a.b.tar.gz", "a.b"),
            ("a.TAR.zst", "a"),
            ("a.tgz", "a"),
        ] {
            assert_eq!(archive_folder_name(Path::new(archive)), folder, "{archive}");
        }
        assert_eq!(archive_file_name("a", ArchiveFormat::TarZst), "a.tar.zst");
    }
}
