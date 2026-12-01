//! What Windows knows about one entry beyond the portable metadata.

use super::{Dacl, Sid, Stream};

pub const ATTRIBUTE_READONLY: u32 = 0x1;
pub const ATTRIBUTE_HIDDEN: u32 = 0x2;
pub const ATTRIBUTE_SYSTEM: u32 = 0x4;
pub const ATTRIBUTE_ARCHIVE: u32 = 0x20;
pub const ATTRIBUTE_NOT_INDEXED: u32 = 0x2000;

/// Whether an entry stands in for another one, as symlinks and junctions do. Other reparse points,
/// such as cloud placeholders, are the entry itself.
#[cfg(any(windows, test))]
pub(super) fn redirects(attributes: u32, reparse_tag: u32) -> bool {
    const REPARSE_POINT: u32 = 0x400;
    const NAME_SURROGATE: u32 = 0x2000_0000;
    attributes & REPARSE_POINT != 0 && reparse_tag & NAME_SURROGATE != 0
}

/// How many of the `len` units of `unit` bytes at address `start` lie inside `block`; `None` when
/// there are none or `start` is outside or misaligned. For values a system call points at.
#[cfg(any(windows, test))]
pub(super) fn units_inside(
    block: std::ops::Range<usize>,
    start: usize,
    len: usize,
    unit: usize,
) -> Option<usize> {
    if !block.contains(&start) || !start.is_multiple_of(unit) {
        return None;
    }
    Some(len.min((block.end - start) / unit)).filter(|&units| units > 0)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WinMeta {
    pub attributes: u32,
    pub file_id: Option<u64>,
    pub links: Option<u32>,
    pub volume: Option<WinVolume>,
    /// The 8.3 name, when the volume keeps one that differs.
    pub short_name: Option<String>,
    pub version: Option<VersionInfo>,
    pub streams: Vec<Stream>,
    /// `None` when the permissions may not be read.
    pub security: Option<Security>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WinVolume {
    pub label: String,
    /// `C:\`.
    pub root: String,
    pub serial: u32,
}

/// The version resource of a program or library.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VersionInfo {
    pub product: Option<String>,
    pub version: Option<String>,
    pub company: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Security {
    pub owner: Option<Account>,
    /// `None` when there is no list and everyone has full access.
    pub dacl: Option<Dacl>,
    /// Every account of the list with its name.
    pub accounts: Vec<Account>,
    /// For each entry of the list the folder it comes from, if it is inherited and known.
    pub sources: Vec<Option<String>>,
    /// The user may change the list.
    pub writable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub sid: Sid,
    /// `DOMAIN\name`, or the SID as text when it has no name.
    pub name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_junctions_redirect() {
        assert!(redirects(0x410, 0xA000_0003), "junction");
        assert!(redirects(0x420, 0xA000_000C), "symlink");
    }

    #[test]
    fn plain_entries_and_cloud_placeholders_do_not() {
        assert!(!redirects(0x10, 0));
        assert!(!redirects(0x20, 0xA000_000C), "no reparse point");
        assert!(!redirects(0x420, 0x9000_001A), "cloud file");
    }

    #[test]
    fn a_value_inside_the_block_is_clamped_to_it() {
        assert_eq!(units_inside(100..200, 100, 10, 2), Some(10));
        assert_eq!(units_inside(100..200, 190, 10, 2), Some(5));
        assert_eq!(units_inside(100..200, 199, usize::MAX, 1), Some(1));
    }

    #[test]
    fn a_value_outside_empty_or_misaligned_is_refused() {
        for (start, len, unit) in [
            (99, 4, 1),
            (200, 4, 1),
            (101, 4, 2),
            (150, 0, 1),
            (199, 4, 4),
        ] {
            assert_eq!(units_inside(100..200, start, len, unit), None, "{start}");
        }
    }
}
