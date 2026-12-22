//! Linux backend: getdents64 via `RawDir`, dirfd-relative statx, statfs + sysfs storage detection.

use super::probe_cache::{TtlCache, cached};
use crate::listing::known_birth_time;
use crate::pool::run_in_pool;
use crate::{EntryKind, FsCaps, FsKind, Listing, StorageKind, Strategy, VolumeInfo};
use rayon::prelude::*;
use rustix::fs::{
    AtFlags, CWD, FileType, Mode, OFlags, RawDir, StatxFlags, StatxTimestamp, major, minor, openat,
    statfs, statx,
};
use std::cell::RefCell;
use std::ffi::CStr;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Stat calls handed to one rayon task; amortises scheduling over ~tens of microseconds of syscalls.
const STAT_CHUNK: usize = 256;
/// Below this many entries the pool hand-off costs more than it saves.
const MIN_PARALLEL_ENTRIES: usize = 512;

#[derive(Clone, Copy)]
struct Stat {
    size: u64,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
}

pub(crate) fn enumerate(
    dir: &Path,
    strategy: &Strategy,
    metadata: bool,
    out: &mut Listing,
) -> io::Result<()> {
    let fd = openat(
        CWD,
        dir,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let first = out.entries.len();
    let cnames = with_buffer(strategy.buf_size.max(4096), |buf| {
        read_entries(fd.as_fd(), buf, metadata, out)
    })?;

    if metadata {
        let stats = stat_all(fd.as_fd(), &cnames, &out.entries[first..], strategy);
        for (e, s) in out.entries[first..].iter_mut().zip(stats) {
            if let Some(s) = s {
                e.size = Some(s.size);
                e.modified = s.modified;
                e.created = s.created;
            }
        }
    }
    Ok(())
}

thread_local! {
    static DIR_BUF: RefCell<Vec<MaybeUninit<u8>>> = const { RefCell::new(Vec::new()) };
}

/// Lends this thread's directory read buffer, grown to `len`. `f` must not re-enter `enumerate`:
/// a rayon worker blocked in `stat_all` may steal another listing task.
fn with_buffer<R>(len: usize, f: impl FnOnce(&mut [MaybeUninit<u8>]) -> R) -> R {
    DIR_BUF.with_borrow_mut(|buf| {
        if buf.len() < len {
            buf.resize(len, MaybeUninit::uninit());
        }
        f(&mut buf[..len])
    })
}

/// NUL-terminated copies of the names, so statx can use them without allocating per entry.
#[derive(Default)]
struct CNames {
    bytes: Vec<u8>,
    ends: Vec<usize>,
}

impl CNames {
    fn push(&mut self, name: &CStr) {
        self.bytes.extend_from_slice(name.to_bytes_with_nul());
        self.ends.push(self.bytes.len());
    }

    fn get(&self, i: usize) -> &CStr {
        let start = if i == 0 { 0 } else { self.ends[i - 1] };
        CStr::from_bytes_with_nul(&self.bytes[start..self.ends[i]])
            .expect("names are NUL-terminated copies")
    }
}

/// Pushes every entry into `out`; collects NUL-terminated names only when `metadata` needs statx.
fn read_entries(
    fd: BorrowedFd<'_>,
    buf: &mut [MaybeUninit<u8>],
    metadata: bool,
    out: &mut Listing,
) -> io::Result<CNames> {
    let mut cnames = CNames::default();
    let mut raw = RawDir::new(fd, buf);
    while let Some(entry) = raw.next() {
        let entry = entry?;
        let name = entry.file_name();
        let bytes = name.to_bytes();
        let Some(&lead) = bytes.first() else {
            continue;
        };
        if bytes == b"." || bytes == b".." {
            continue;
        }
        let kind = match entry.file_type() {
            FileType::Unknown => kind_via_statx(fd, name),
            t => kind_from_file_type(t),
        };
        out.push_encoded(bytes, kind, lead == b'.', entry.ino())?;
        if metadata {
            cnames.push(name);
        }
    }
    Ok(cnames)
}

fn kind_from_file_type(t: FileType) -> EntryKind {
    match t {
        FileType::RegularFile => EntryKind::File,
        FileType::Directory => EntryKind::Dir,
        FileType::Symlink => EntryKind::Symlink,
        _ => EntryKind::Other,
    }
}

fn kind_via_statx(dirfd: BorrowedFd<'_>, name: &CStr) -> EntryKind {
    statx(dirfd, name, AtFlags::SYMLINK_NOFOLLOW, StatxFlags::TYPE).map_or(EntryKind::Other, |s| {
        kind_from_file_type(FileType::from_raw_mode(s.stx_mode.into()))
    })
}

fn stat_one(dirfd: BorrowedFd<'_>, name: &CStr) -> Option<Stat> {
    let flags = StatxFlags::TYPE | StatxFlags::SIZE | StatxFlags::MTIME | StatxFlags::BTIME;
    let s = statx(dirfd, name, AtFlags::SYMLINK_NOFOLLOW, flags).ok()?;
    // Unlike the other fields, the birth time is valid only where the filesystem set its mask bit.
    let has_btime = s.stx_mask & StatxFlags::BTIME.bits() != 0;
    Some(Stat {
        size: s.stx_size,
        modified: system_time(&s.stx_mtime),
        created: has_btime
            .then(|| system_time(&s.stx_btime))
            .flatten()
            .and_then(known_birth_time),
    })
}

/// Pre-1970 stamps: seconds count backwards, nanoseconds forwards (as std does).
fn system_time(t: &StatxTimestamp) -> Option<SystemTime> {
    let nanos = Duration::from_nanos(u64::from(t.tv_nsec));
    let secs = Duration::from_secs(t.tv_sec.unsigned_abs());
    if t.tv_sec >= 0 {
        UNIX_EPOCH.checked_add(secs)
    } else {
        UNIX_EPOCH.checked_sub(secs)
    }
    .and_then(|t| t.checked_add(nanos))
}

fn stat_all(
    dirfd: BorrowedFd<'_>,
    cnames: &CNames,
    entries: &[crate::Entry],
    strategy: &Strategy,
) -> Vec<Option<Stat>> {
    let n = entries.len();
    let mut order: Vec<usize> = (0..n).collect();
    if strategy.inode_order {
        order.sort_unstable_by_key(|&i| entries[i].inode);
    }
    let one = |i: usize| stat_one(dirfd, cnames.get(i));

    let mut results = vec![None; n];
    if strategy.stat_threads <= 1 || n < MIN_PARALLEL_ENTRIES {
        for &i in &order {
            results[i] = one(i);
        }
        return results;
    }
    let done: Vec<Vec<(usize, Option<Stat>)>> = run_in_pool(strategy.stat_threads, || {
        order
            .par_chunks(STAT_CHUNK)
            .map(|c| c.iter().map(|&i| (i, one(i))).collect())
            .collect()
    });
    for (i, s) in done.into_iter().flatten() {
        results[i] = s;
    }
    results
}

static STORAGE: Mutex<TtlCache<u64, StorageKind>> = Mutex::new(TtlCache::new());
static VOLUMES: Mutex<TtlCache<u64, VolumeInfo>> = Mutex::new(TtlCache::new());

/// One `stat` for the volume identity; the `statfs` and sysfs probes run once per volume.
pub(crate) fn detect_storage(path: &Path) -> StorageKind {
    match rustix::fs::stat(path) {
        Ok(st) => cached(&STORAGE, st.st_dev, || probe_storage(path, st.st_dev)),
        Err(e) => unknown_storage(path, e),
    }
}

fn probe_storage(path: &Path, dev: u64) -> StorageKind {
    let fs = match statfs(path) {
        Ok(fs) => fs,
        Err(e) => return unknown_storage(path, e),
    };
    // f_type is signed or 32-bit depending on the arch; compare the low 32 bits.
    kind_from_fs_magic(fs.f_type as u64 & 0xFFFF_FFFF)
        .unwrap_or_else(|| rotational_kind(major(dev), minor(dev)))
}

fn unknown_storage(path: &Path, err: rustix::io::Errno) -> StorageKind {
    log::debug!("storage of {} unknown: {err}", path.display());
    StorageKind::Unknown
}

/// Network and FUSE-like filesystems by `statfs` magic; `None` means "ask the block device".
fn kind_from_fs_magic(magic: u64) -> Option<StorageKind> {
    const NFS: u64 = 0x6969;
    const CIFS: u64 = 0xFF53_4D42;
    const SMB2: u64 = 0xFE53_4D42;
    const SMB: u64 = 0x517B;
    const V9FS: u64 = 0x0102_1997;
    const FUSE: u64 = 0x6573_5546;
    const CEPH: u64 = 0x00C3_6400;
    const AFS: u64 = 0x5346_414F;
    matches!(magic, NFS | CIFS | SMB2 | SMB | V9FS | FUSE | CEPH | AFS)
        .then_some(StorageKind::Network)
}

/// Reads `rel` of the block device, falling back to its parent disk: a partition has no
/// `queue/`, `device/` or `removable` of its own.
fn block_attr(major: u32, minor: u32, rel: &str) -> Option<String> {
    let base = format!("/sys/dev/block/{major}:{minor}");
    [format!("{base}/{rel}"), format!("{base}/../{rel}")]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
}

fn rotational_kind(major: u32, minor: u32) -> StorageKind {
    let rotational = block_attr(major, minor, "queue/rotational");
    let model = block_attr(major, minor, "device/model").unwrap_or_default();
    kind_from_block_info(rotational.as_deref(), &model)
}

/// One `stat` for the volume identity; the `statfs` and sysfs probes run once per volume.
pub(crate) fn volume_info(path: &Path) -> VolumeInfo {
    match rustix::fs::stat(path) {
        Ok(st) => cached(&VOLUMES, st.st_dev, || probe_volume(path, st.st_dev)),
        Err(e) => {
            log::warn!("cannot probe volume of {}: {e}", path.display());
            VolumeInfo::unknown(None)
        }
    }
}

fn probe_volume(path: &Path, id: u64) -> VolumeInfo {
    let fs = match statfs(path) {
        Ok(fs) => fs,
        Err(e) => {
            log::warn!("cannot probe filesystem of {}: {e}", path.display());
            return VolumeInfo::unknown(Some(id));
        }
    };
    let magic = fs.f_type as u64 & 0xFFFF_FFFF;
    let kind = fs_kind_from_magic(magic);
    VolumeInfo {
        id: Some(id),
        fs: kind,
        storage: kind_from_fs_magic(magic).unwrap_or_else(|| block_storage(id)),
        caps: FsCaps::for_fs(kind),
    }
}

fn block_storage(dev: u64) -> StorageKind {
    let (major, minor) = (major(dev), minor(dev));
    let device = std::fs::canonicalize(format!("/sys/dev/block/{major}:{minor}")).ok();
    let flag = block_attr(major, minor, "removable");
    if is_removable(flag.as_deref(), device.as_deref().and_then(Path::to_str)) {
        StorageKind::Removable
    } else {
        rotational_kind(major, minor)
    }
}

/// `removable` is the sysfs flag; `device` the resolved `/sys/dev/block/M:m` path,
/// which runs through `.../usbN/...` for USB disks that do not set the flag (most USB SSDs).
fn is_removable(removable: Option<&str>, device: Option<&str>) -> bool {
    removable.map(str::trim) == Some("1")
        || device.is_some_and(|d| d.split('/').any(|part| part.starts_with("usb")))
}

fn fs_kind_from_magic(magic: u64) -> FsKind {
    match magic {
        0x9123_683E => FsKind::Btrfs,
        0x5846_5342 => FsKind::Xfs,
        0xEF53 => FsKind::Ext4,
        0xCA45_1A4E => FsKind::Bcachefs,
        0x2FC1_2FC1 => FsKind::Zfs,
        0xF2F5_2010 => FsKind::F2fs,
        0x0102_1994 => FsKind::Tmpfs,
        0x4D44 => FsKind::Fat,
        0x2011_BAB0 => FsKind::Exfat,
        0x7366_746E | 0x5346_544E => FsKind::Ntfs,
        0x6969 => FsKind::Nfs,
        0xFF53_4D42 | 0xFE53_4D42 | 0x517B => FsKind::Smb,
        0x6573_5546 => FsKind::Fuse,
        _ => FsKind::Other,
    }
}

/// Hypervisor disks (Hyper-V/WSL2, QEMU, VirtualBox, VMware) report `rotational=1`
/// by default without knowing the backing media, so their flag is not trusted.
// ponytail: model-string heuristic; measure seek latency if VMs on real HDDs matter.
fn kind_from_block_info(rotational: Option<&str>, model: &str) -> StorageKind {
    let model = model.to_ascii_lowercase();
    let virtual_disk = ["virtual", "qemu", "vbox"]
        .iter()
        .any(|m| model.contains(m));
    match rotational.map(str::trim) {
        Some("1") if virtual_disk => StorageKind::Unknown,
        Some("1") => StorageKind::Hdd,
        Some("0") => StorageKind::Ssd,
        _ => StorageKind::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_disks_do_not_count_as_hdd() {
        assert_eq!(
            kind_from_block_info(Some("1\n"), "Virtual Disk    \n"),
            StorageKind::Unknown
        );
        assert_eq!(
            kind_from_block_info(Some("1"), "QEMU HARDDISK"),
            StorageKind::Unknown
        );
        assert_eq!(
            kind_from_block_info(Some("1"), "ST4000DM004"),
            StorageKind::Hdd
        );
        assert_eq!(
            kind_from_block_info(Some("0"), "Samsung SSD 980"),
            StorageKind::Ssd
        );
        assert_eq!(kind_from_block_info(None, ""), StorageKind::Unknown);
    }

    #[test]
    fn fs_magics_map_to_kinds() {
        for (magic, kind) in [
            (0x9123_683E, FsKind::Btrfs),
            (0x5846_5342, FsKind::Xfs),
            (0xEF53, FsKind::Ext4),
            (0xCA45_1A4E, FsKind::Bcachefs),
            (0x2FC1_2FC1, FsKind::Zfs),
            (0xF2F5_2010, FsKind::F2fs),
            (0x0102_1994, FsKind::Tmpfs),
            (0x4D44, FsKind::Fat),
            (0x2011_BAB0, FsKind::Exfat),
            (0x7366_746E, FsKind::Ntfs),
            (0x6969, FsKind::Nfs),
            (0xFF53_4D42, FsKind::Smb),
            (0x6573_5546, FsKind::Fuse),
            (0x0102_1997, FsKind::Other),
        ] {
            assert_eq!(fs_kind_from_magic(magic), kind, "{magic:#x}");
        }
    }

    #[test]
    fn removable_by_flag_or_usb_path() {
        assert!(is_removable(Some("1\n"), None));
        assert!(is_removable(
            Some("0\n"),
            Some(
                "/sys/devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0/host6/target6:0:0/6:0:0:0/block/sdb"
            )
        ));
        assert!(!is_removable(
            Some("0"),
            Some("/sys/devices/pci0000:00/0000:00:1d.0/0000:3d:00.0/nvme/nvme0/nvme0n1")
        ));
        assert!(!is_removable(None, None));
    }

    #[test]
    fn volume_info_of_a_temp_dir_is_sane() {
        let dir = tempfile::tempdir().unwrap();
        let info = volume_info(dir.path());
        assert_eq!(info.id, Some(rustix::fs::stat(dir.path()).unwrap().st_dev));
        assert_eq!(info.caps, FsCaps::for_fs(info.fs));
    }

    #[test]
    fn network_magics_are_network_and_others_are_not() {
        for m in [
            0x6969,
            0xFF53_4D42,
            0xFE53_4D42,
            0x517B,
            0x0102_1997,
            0x6573_5546,
            0x00C3_6400,
            0x5346_414F,
        ] {
            assert_eq!(kind_from_fs_magic(m), Some(StorageKind::Network), "{m:#x}");
        }
        assert_eq!(kind_from_fs_magic(0xEF53), None); // ext4
        assert_eq!(kind_from_fs_magic(0x9123_683E), None); // btrfs
    }

    #[test]
    fn tmpfs_is_recognised_by_its_magic() {
        let shm = Path::new("/dev/shm");
        if statfs(shm).is_ok_and(|fs| fs.f_type as u64 == 0x0102_1994) {
            assert_eq!(volume_info(shm).fs, FsKind::Tmpfs);
        }
    }

    #[test]
    fn block_attributes_are_read_from_sysfs() {
        // Containers may expose no block devices.
        let devices = std::fs::read_dir("/sys/dev/block")
            .into_iter()
            .flatten()
            .flatten();
        for device in devices {
            let id = device.file_name().into_string().unwrap();
            let (major, minor) = id.split_once(':').unwrap();
            let dev = block_attr(major.parse().unwrap(), minor.parse().unwrap(), "dev");
            assert_eq!(dev.as_deref().map(str::trim), Some(id.as_str()));
        }
        assert_eq!(block_attr(0, 0, "dev"), None);
    }

    #[test]
    fn a_missing_path_is_unknown_storage_on_an_unknown_volume() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        assert_eq!(detect_storage(&gone), StorageKind::Unknown);
        assert_eq!(volume_info(&gone), VolumeInfo::unknown(None));
        // The folder can vanish between the `stat` and the `statfs`.
        assert_eq!(probe_storage(&gone, 0), StorageKind::Unknown);
        assert_eq!(probe_volume(&gone, 7), VolumeInfo::unknown(Some(7)));
    }

    #[test]
    fn a_device_without_sysfs_entries_is_of_unknown_kind() {
        assert_eq!(rotational_kind(0, 0), StorageKind::Unknown);
        assert_eq!(block_storage(0), StorageKind::Unknown);
    }

    #[test]
    fn entry_kinds_can_be_asked_of_statx() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("f"), "").unwrap();
        std::os::unix::fs::symlink("f", dir.path().join("l")).unwrap();
        let fd = std::fs::File::open(dir.path()).unwrap();
        for (name, kind) in [
            (c".", EntryKind::Dir),
            (c"f", EntryKind::File),
            (c"l", EntryKind::Symlink),
            (c"gone", EntryKind::Other),
        ] {
            assert_eq!(kind_via_statx(fd.as_fd(), name), kind, "{name:?}");
        }
    }

    #[test]
    fn stamps_before_1970_count_backwards_from_the_epoch() {
        let mut stamp: StatxTimestamp =
            rustix::fs::statx(CWD, ".", AtFlags::empty(), StatxFlags::MTIME)
                .unwrap()
                .stx_mtime;
        (stamp.tv_sec, stamp.tv_nsec) = (-2, 500);
        let expected = UNIX_EPOCH - Duration::from_secs(2) + Duration::from_nanos(500);
        assert_eq!(system_time(&stamp), Some(expected));
    }

    #[test]
    fn every_stat_schedule_fills_every_entry() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..MIN_PARALLEL_ENTRIES {
            std::fs::write(dir.path().join(n.to_string()), "x").unwrap();
        }
        for stat_threads in [1, 2] {
            let strategy = Strategy {
                stat_threads,
                inode_order: true,
                ..Strategy::for_kind(StorageKind::Ssd, 1)
            };
            let mut listing = Listing::default();
            enumerate(dir.path(), &strategy, true, &mut listing).unwrap();
            assert_eq!(listing.entries.len(), MIN_PARALLEL_ENTRIES);
            assert!(listing.entries.iter().all(|e| e.size == Some(1)));
        }
    }
}
