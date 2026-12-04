use super::*;
use crate::volume::FsCaps;

fn volume(fs: FsKind, storage: StorageKind) -> VolumeInfo {
    VolumeInfo {
        id: Some(1),
        fs,
        storage,
        caps: FsCaps::for_fs(fs),
    }
}

#[test]
fn used_fraction_of_an_empty_volume_is_zero() {
    assert_eq!(SpaceInfo { total: 0, free: 0 }.used_fraction(), 0.0);
}

#[test]
fn used_fraction_is_the_share_in_use() {
    assert_eq!(
        SpaceInfo {
            total: 200,
            free: 50
        }
        .used_fraction(),
        0.75
    );
}

#[test]
fn free_above_total_does_not_underflow() {
    assert_eq!(
        SpaceInfo {
            total: 10,
            free: 20
        }
        .used_fraction(),
        0.0
    );
}

#[test]
fn low_space_starts_below_ten_percent_free() {
    assert!(
        SpaceInfo {
            total: 100,
            free: 9
        }
        .is_low()
    );
    assert!(
        !SpaceInfo {
            total: 100,
            free: 10
        }
        .is_low()
    );
    assert!(!SpaceInfo { total: 0, free: 0 }.is_low());
}

#[test]
fn local_volumes_are_probed() {
    for storage in [StorageKind::Ssd, StorageKind::Hdd, StorageKind::Removable] {
        assert!(
            is_probe_eligible(&volume(FsKind::Ext4, storage)),
            "{storage}"
        );
    }
}

#[test]
fn network_remote_and_unknown_storage_is_never_probed() {
    for storage in [
        StorageKind::Network,
        StorageKind::Remote,
        StorageKind::Unknown,
    ] {
        assert!(
            !is_probe_eligible(&volume(FsKind::Ext4, storage)),
            "{storage}"
        );
    }
}

#[test]
fn network_and_fuse_file_systems_are_never_probed() {
    for fs in [FsKind::Nfs, FsKind::Smb, FsKind::Fuse] {
        assert!(!is_probe_eligible(&volume(fs, StorageKind::Ssd)), "{fs:?}");
    }
}

#[test]
fn probing_a_real_folder_reports_a_consistent_capacity() {
    let dir = tempfile::tempdir().unwrap();
    let Some(space) = probe_free_space(dir.path()) else {
        return;
    };
    assert!(space.total > 0 && space.free <= space.total);
}
