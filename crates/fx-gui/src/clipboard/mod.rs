//! The operating system's clipboard: file lists for `fx-app`, and the text shortcuts of text fields.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(all(unix, not(target_os = "macos")), path = "x11.rs")]
mod files;
mod text;
#[cfg(all(unix, not(target_os = "macos")))]
pub mod uri_list;

pub use files::OsFiles;
pub use text::{TextShortcuts, system_text};

#[cfg(test)]
mod tests {
    use super::*;
    use fx_app::{ClipboardFiles, SystemClipboard};

    /// Replaces the clipboard of the machine, so it only runs where asked to (CI).
    #[test]
    #[ignore = "uses the real system clipboard"]
    fn files_round_trip_through_the_system_clipboard() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join("a b é.txt");
        std::fs::write(&path, b"x").unwrap();
        // Windows canonical paths carry a `\\?\` prefix that its clipboard does not keep.
        let path = std::path::PathBuf::from(path.to_string_lossy().trim_start_matches(r"\\?\"));
        let (mut writer, mut reader) = (OsFiles::new(), OsFiles::new());
        for cut in [true, false] {
            writer.write(&ClipboardFiles {
                paths: vec![path.clone()],
                cut,
            });
            let read = reader.read();
            assert_eq!(read.paths.len(), 1);
            assert_eq!(std::fs::read(&read.paths[0]).unwrap(), b"x");
            // The macOS pasteboard returns names in decomposed Unicode: the same file, other bytes.
            if !cfg!(target_os = "macos") {
                assert_eq!(read.paths[0], path);
            }
            assert_eq!(read.cut, cut && !cfg!(target_os = "macos"));
        }
        writer.clear();
        assert!(reader.read().paths.is_empty());
    }
}
