use super::*;

fn mount(dev: &str, root: &str, at: &str, fstype: &str, source: &str) -> Mount {
    Mount {
        dev: dev.into(),
        root: root.into(),
        mount_point: PathBuf::from(at),
        fstype: fstype.into(),
        source: source.into(),
    }
}

fn kind(at: &str, fstype: &str, source: &str) -> Option<DeviceKind> {
    classify(&mount("8:1", "/", at, fstype, source))
}

#[test]
fn a_mountinfo_line_is_split_into_its_fields() {
    let line = "36 35 98:0 /root /mnt rw,noatime master:1 shared:2 - ext3 /dev/root rw";
    assert_eq!(
        parse(line),
        [mount("98:0", "/root", "/mnt", "ext3", "/dev/root")]
    );
}

#[test]
fn octal_escapes_in_paths_are_decoded() {
    let line = r"1 0 8:1 / /media/me/My\040Disk rw - vfat /dev/sdb1 rw";
    assert_eq!(
        parse(line)[0].mount_point,
        PathBuf::from("/media/me/My Disk")
    );
    assert_eq!(unescape(r"a\134b"), r"a\b");
    assert_eq!(unescape(r"a\xyz"), r"a\xyz");
    assert_eq!(unescape(r"end\04"), r"end\04");
}

#[test]
fn malformed_lines_are_skipped() {
    assert!(parse("garbage\n\n1 2 3 - \n").is_empty());
}

#[test]
fn media_directories_hold_removable_drives_and_discs() {
    assert_eq!(
        kind("/media/me/USB", "vfat", "/dev/sdb1"),
        Some(DeviceKind::Removable)
    );
    assert_eq!(
        kind("/run/media/me/USB", "exfat", "/dev/sdc1"),
        Some(DeviceKind::Removable)
    );
    assert_eq!(
        kind("/media/me/DISC", "iso9660", "/dev/sr0"),
        Some(DeviceKind::Optical)
    );
    assert_eq!(
        kind("/media/me/DISC", "udf", "/dev/sr0"),
        Some(DeviceKind::Optical)
    );
}

#[test]
fn other_block_devices_are_fixed() {
    assert_eq!(kind("/data", "ext4", "/dev/sdb1"), Some(DeviceKind::Fixed));
    assert_eq!(
        kind("/mnt/disk", "btrfs", "/dev/nvme0n1p2"),
        Some(DeviceKind::Fixed)
    );
}

#[test]
fn network_file_systems_are_network_devices() {
    for fstype in ["nfs", "nfs4", "cifs", "smb3", "fuse.sshfs", "ceph"] {
        assert_eq!(
            kind("/mnt/nas", fstype, "nas:/x"),
            Some(DeviceKind::Network),
            "{fstype}"
        );
    }
}

#[test]
fn wsl_drives_count_only_under_mnt() {
    assert_eq!(kind("/mnt/c", "9p", "C:\\"), Some(DeviceKind::Fixed));
    assert_eq!(kind("/mnt/c", "drvfs", "C:\\"), Some(DeviceKind::Fixed));
    assert_eq!(kind("/other", "9p", "C:\\"), None);
}

#[test]
fn pseudo_system_and_virtual_mounts_are_hidden() {
    assert_eq!(kind("/tmp", "tmpfs", "tmpfs"), None);
    assert_eq!(kind("/boot/efi", "vfat", "/dev/sda1"), None);
    assert_eq!(kind("/var/lib/docker", "ext4", "/dev/sda2"), None);
    assert_eq!(kind("/snap/core/1", "squashfs", "/dev/loop3"), None);
    assert_eq!(kind("/mnt/img", "ext4", "/dev/loop0"), None);
    assert_eq!(kind("/mnt/s", "squashfs", "/dev/sdb"), None);
    assert_eq!(kind("/", "ext4", "/dev/sda1"), None);
}

#[test]
fn bind_mounts_and_the_root_file_system_are_not_listed_again() {
    let mounts = vec![
        mount("8:1", "/", "/", "ext4", "/dev/sda1"),
        mount("8:1", "/home", "/home", "ext4", "/dev/sda1"),
        mount("8:17", "/", "/data", "ext4", "/dev/sdb1"),
        mount("8:17", "/", "/srv/bind", "ext4", "/dev/sdb1"),
    ];
    let listed = select(mounts);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].0.mount_point, PathBuf::from("/data"));
}

#[test]
fn a_whole_file_system_mount_wins_over_an_earlier_subvolume() {
    let listed = select(vec![
        mount("8:17", "/sub", "/mnt/sub", "btrfs", "/dev/sdb1"),
        mount("8:17", "/", "/mnt/all", "btrfs", "/dev/sdb1"),
    ]);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].0.mount_point, PathBuf::from("/mnt/all"));
}

#[test]
fn removable_media_is_labelled_by_its_mount_folder_and_others_by_path() {
    let usb = device(
        mount("8:2", "/", "/media/me/STICK", "vfat", "/dev/sdb1"),
        DeviceKind::Removable,
    );
    assert_eq!(usb.label, "STICK");
    let disk = device(
        mount("8:3", "/", "/data/big", "ext4", "/dev/sdc1"),
        DeviceKind::Fixed,
    );
    assert_eq!(disk.label, "/data/big");
    assert!(!disk.offline);
}

#[test]
fn a_fixed_disk_the_kernel_flags_removable_is_upgraded() {
    let text = "1 0 8:1 / / rw - ext4 /dev/sda1 rw\n2 1 8:17 / /mnt/usb rw - ext4 /dev/sdb1 rw\n3 1 8:33 / /mnt/hdd rw - ext4 /dev/sdc1 rw\n";
    let found = devices_from(text, |source| source == "/dev/sdb1");
    let kinds: Vec<_> = found.iter().map(|d| (d.path.clone(), d.kind)).collect();
    assert_eq!(
        kinds,
        [
            (PathBuf::from("/mnt/usb"), DeviceKind::Removable),
            (PathBuf::from("/mnt/hdd"), DeviceKind::Fixed),
        ]
    );
}
