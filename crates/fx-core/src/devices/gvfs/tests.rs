use super::*;

#[test]
fn an_smb_share_reads_as_share_on_server() {
    assert_eq!(
        label("smb-share:server=nas,share=media").as_deref(),
        Some("media on nas")
    );
}

#[test]
fn other_mounts_are_named_after_their_host_with_escapes_decoded() {
    assert_eq!(label("mtp:host=Pixel_7").as_deref(), Some("Pixel_7"));
    assert_eq!(
        label("sftp:host=my%20box,user=me").as_deref(),
        Some("my box")
    );
}

#[test]
fn a_mount_without_a_host_keeps_its_entry_name_and_a_name_without_scheme_has_no_label() {
    assert_eq!(label("afc:uuid=1").as_deref(), Some("afc:uuid=1"));
    assert_eq!(label("nocolon"), None);
}

#[test]
fn the_address_to_remount_is_rebuilt_from_the_entry() {
    assert_eq!(
        uri("smb-share:server=nas,share=media").as_deref(),
        Some("smb://nas/media")
    );
    assert_eq!(uri("sftp:host=box").as_deref(), Some("sftp://box/"));
    assert_eq!(
        uri("sftp:host=box,user=me,port=2222").as_deref(),
        Some("sftp://me@box:2222/")
    );
    assert_eq!(uri("afc:uuid=1"), None);
    assert_eq!(uri("nocolon"), None);
}

#[test]
fn discover_lists_entries_and_skips_names_it_cannot_read() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["smb-share:server=a,share=b", "mtp:host=Phone", "junk"] {
        std::fs::create_dir(dir.path().join(name)).unwrap();
    }
    let mut found = discover(dir.path());
    found.sort_by(|a, b| a.label.cmp(&b.label));
    let labels: Vec<_> = found.iter().map(|d| d.label.as_str()).collect();
    assert_eq!(labels, ["Phone", "b on a"]);
    assert!(
        found
            .iter()
            .all(|d| d.kind == DeviceKind::Gvfs && !d.offline)
    );
    assert_eq!(found[0].source, "mtp:host=Phone");
}

#[test]
fn discover_of_a_missing_folder_is_empty() {
    assert!(discover(Path::new("/nonexistent/gvfs")).is_empty());
}

#[test]
fn mounts_live_under_the_runtime_directory_of_the_user() {
    assert_eq!(root_in(Some("/run/me".into())), Path::new("/run/me/gvfs"));
    let fallback = root_in(None);
    let uid = rustix::process::getuid().as_raw();
    assert_eq!(fallback, PathBuf::from(format!("/run/user/{uid}/gvfs")));
    assert_eq!(root_in(Some(OsString::new())), fallback);
}

#[test]
fn a_device_without_an_address_cannot_be_mounted_again() {
    let device = Device {
        path: PathBuf::from("/x"),
        label: "x".into(),
        kind: DeviceKind::Gvfs,
        source: "afc:uuid=1".into(),
        offline: false,
    };
    assert!(
        address(&device)
            .unwrap_err()
            .reason()
            .contains("no address")
    );
}
