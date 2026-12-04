use super::*;

fn remote(url: &str) -> Endpoint {
    Endpoint::remote(url.parse().unwrap(), Arc::new(LocalFs))
}

#[test]
fn components_that_navigate_or_hide_a_nul_are_refused() {
    for name in ["", ".", "..", "a/b", "a\0b"] {
        assert!(check_component(name, false).is_err(), "{name:?}");
    }
}

#[test]
fn backslash_and_colon_are_only_unsafe_on_a_windows_destination() {
    for name in ["a\\b", "c:x", "a:b"] {
        assert!(check_component(name, false).is_ok(), "{name:?}");
        assert!(check_component(name, true).is_err(), "{name:?}");
    }
}

#[test]
fn ordinary_names_pass() {
    for name in ["file.txt", "ünï", "...", " spaced "] {
        assert!(check_component(name, true).is_ok(), "{name:?}");
    }
}

#[test]
fn child_extends_both_location_and_path() {
    let child = remote("sftp://box/a").child(OsStr::new("b")).unwrap();
    assert_eq!(child.shown(), PathBuf::from("sftp://box/a/b"));
    assert_eq!(child.path().as_str(), "/a/b");
    assert_eq!(child.name(), OsStr::new("b"));
}

#[test]
fn child_refuses_unsafe_names() {
    let dir = remote("sftp://box/a");
    assert!(dir.child(OsStr::new("..")).is_err());
    assert!(dir.child(OsStr::new("x/y")).is_err());
}

#[test]
fn sibling_replaces_the_last_component_and_a_root_has_none() {
    let sibling = remote("sftp://box/a/b").sibling(OsStr::new("c")).unwrap();
    assert_eq!(sibling.path().as_str(), "/a/c");
    assert!(remote("sftp://box/").sibling(OsStr::new("c")).is_err());
}

#[test]
fn same_server_needs_a_server_and_equal_ids() {
    let (a, b, other) = (
        remote("sftp://box/x"),
        remote("sftp://box/y"),
        remote("sftp://elsewhere/x"),
    );
    let local = Endpoint::local(Path::new("/tmp")).unwrap();
    assert!(a.on_same_server(&b));
    assert!(!a.on_same_server(&other));
    assert!(!local.on_same_server(&local));
}

#[test]
fn is_inside_matches_whole_components_only() {
    let folder = remote("sftp://box/a");
    assert!(remote("sftp://box/a/b/c").is_inside(&folder));
    assert!(folder.is_inside(&folder));
    assert!(!remote("sftp://box/ab").is_inside(&folder));
    assert!(!remote("sftp://other/a/b").is_inside(&folder));
    assert!(remote("sftp://box/a").is_inside(&remote("sftp://box/")));
}

#[test]
fn same_entry_compares_server_and_path() {
    assert!(remote("sftp://box/a").is_same_entry(&remote("sftp://box/a")));
    assert!(!remote("sftp://box/a").is_same_entry(&remote("sftp://box/b")));
    assert!(!remote("sftp://box/a").is_same_entry(&remote("sftp://other/a")));
}

#[test]
fn fs_errors_map_to_io_kinds() {
    let kind = |e: FsError| io_error(e).kind();
    assert_eq!(kind(FsError::NotFound), io::ErrorKind::NotFound);
    assert_eq!(
        kind(FsError::Auth("x".into())),
        io::ErrorKind::PermissionDenied
    );
    assert_eq!(kind(FsError::AlreadyExists), io::ErrorKind::AlreadyExists);
    assert_eq!(kind(FsError::Unsupported), io::ErrorKind::Unsupported);
    assert_eq!(
        kind(FsError::Connection("x".into())),
        io::ErrorKind::ConnectionAborted
    );
    assert_eq!(kind(FsError::Protocol("x".into())), io::ErrorKind::Other);
    assert_eq!(
        kind(FsError::Io(io::Error::from(io::ErrorKind::TimedOut))),
        io::ErrorKind::TimedOut
    );
}

#[test]
fn a_local_endpoint_shows_its_path() {
    let local = Endpoint::local(Path::new("/tmp/x")).unwrap();
    assert_eq!(local.shown(), PathBuf::from("/tmp/x"));
    assert!(local.server().is_none());
}
