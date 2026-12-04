use super::*;

#[test]
fn drive_paths_get_a_leading_slash() {
    assert_eq!(windows_to_slash(r"C:\x\y"), "/C:/x/y");
    assert_eq!(windows_to_slash("C:"), "/C:");
}

#[test]
fn unc_and_verbatim_prefixes_become_reserved_first_components() {
    assert_eq!(windows_to_slash(r"\\srv\share\x"), "/UNC/srv/share/x");
    assert_eq!(windows_to_slash(r"\\?\C:\x"), "/VERBATIM/C:/x");
}

#[test]
fn slash_paths_map_back_to_windows_form() {
    assert_eq!(slash_to_windows("/C:/x/y"), r"C:\x\y");
    assert_eq!(slash_to_windows("/UNC/srv/share/x"), r"\\srv\share\x");
    assert_eq!(slash_to_windows("/VERBATIM/C:/x"), r"\\?\C:\x");
}

#[test]
fn a_bare_drive_gets_its_root_separator() {
    assert_eq!(slash_to_windows("/C:"), r"C:\");
    assert_eq!(slash_to_windows("/C:/"), r"C:\");
}

#[test]
fn windows_mapping_round_trips() {
    for path in [r"C:\a\b", r"\\srv\share\f", r"\\?\D:\deep\er"] {
        assert_eq!(slash_to_windows(&windows_to_slash(path)), path);
    }
}

#[cfg(unix)]
#[test]
fn unix_remote_path_is_the_path_itself() {
    let path = LocalFs::remote_path(Path::new("/tmp/a b")).unwrap();
    assert_eq!(path.as_str(), "/tmp/a b");
    assert_eq!(to_local(&path), PathBuf::from("/tmp/a b"));
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_text_is_invalid_input() {
    use std::os::unix::ffi::OsStrExt;
    let path = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff"));
    let error = LocalFs::remote_path(path).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn entry_kinds_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("f");
    fs::write(&file, b"x").unwrap();
    let kind = |p: &Path| kind_of(fs::symlink_metadata(p).unwrap().file_type());
    assert_eq!(kind(dir.path()), EntryKind::Dir);
    assert_eq!(kind(&file), EntryKind::File);
}
