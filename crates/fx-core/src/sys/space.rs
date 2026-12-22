//! Total and available bytes of the volume holding a path: one `statvfs` or `GetDiskFreeSpaceExW`.

use crate::space::SpaceInfo;
use std::path::Path;

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn capacity(path: &Path) -> Option<SpaceInfo> {
    let st = rustix::fs::statvfs(path).ok()?;
    let unit = widen(st.f_frsize);
    Some(SpaceInfo {
        total: widen(st.f_blocks).saturating_mul(unit),
        free: widen(st.f_bavail).saturating_mul(unit),
    })
}

/// The `statvfs` field types differ per platform (`u32` or `u64`); a plain cast trips clippy where they match.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn widen(value: impl Into<u64>) -> u64 {
    value.into()
}

#[cfg(windows)]
pub(crate) fn capacity(path: &Path) -> Option<SpaceInfo> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide = super::windows::wide_path(path);
    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: `wide` is NUL-terminated; the unused out-pointer is null.
    let ok =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    (ok != 0).then_some(SpaceInfo { total, free })
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub(crate) fn capacity(_path: &Path) -> Option<SpaceInfo> {
    None
}

#[cfg(test)]
mod tests {
    use super::capacity;

    // Asked directly: `probe_free_space` skips volumes of unknown storage, as virtual CI disks are.
    #[test]
    fn a_folder_has_a_capacity_and_a_missing_path_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let space = capacity(dir.path()).unwrap();
        assert!(space.total > 0 && space.free <= space.total, "{space:?}");
        assert_eq!(capacity(&dir.path().join("gone")), None);
    }
}
