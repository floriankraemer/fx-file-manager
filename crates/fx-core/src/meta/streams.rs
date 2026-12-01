//! Alternate data streams, which Windows addresses as `file:name`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The stream Windows marks downloads with.
pub const ZONE_STREAM: &str = "Zone.Identifier";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    pub name: String,
    pub size: u64,
    /// The security zone a [`ZONE_STREAM`] names.
    pub zone: Option<u32>,
}

/// `name` of `:name:$DATA`; `None` for the content itself (`::$DATA`) and other stream types.
pub fn stream_name(raw: &str) -> Option<&str> {
    let name = raw.strip_prefix(':')?.strip_suffix(":$DATA")?;
    (!name.is_empty()).then_some(name)
}

/// The `ZoneId` of a `[ZoneTransfer]` section.
pub fn zone_id(text: &str) -> Option<u32> {
    let mut lines = text.lines().map(str::trim);
    lines.find(|line| line.eq_ignore_ascii_case("[ZoneTransfer]"))?;
    let section = lines.take_while(|line| !line.starts_with('['));
    let mut values = section.filter_map(|line| line.split_once('='));
    let (_, id) = values.find(|(key, _)| key.trim().eq_ignore_ascii_case("ZoneId"))?;
    id.trim().parse().ok()
}

pub(super) fn stream_path(path: &Path, name: &str) -> PathBuf {
    let mut full = path.as_os_str().to_owned();
    full.push(":");
    full.push(name);
    full.into()
}

/// Removes the download mark. A link is refused, as its stream is its target's.
pub fn unblock(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_symlink() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    fs::remove_file(stream_path(path, ZONE_STREAM))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_named_data_streams_have_a_name() {
        assert_eq!(stream_name(":Zone.Identifier:$DATA"), Some(ZONE_STREAM));
        for raw in ["::$DATA", ":x:$INDEX_ALLOCATION", "x:$DATA", ""] {
            assert_eq!(stream_name(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn the_zone_is_read_from_its_section_only() {
        let text = "[ZoneTransfer]\r\nReferrerUrl=a\r\nZoneId = 3\r\n";
        assert_eq!(zone_id(text), Some(3));
        for text in [
            "",
            "ZoneId=3",
            "[ZoneTransfer]\nZoneId=x",
            "[ZoneTransfer]\n[o]\nZoneId=3",
        ] {
            assert_eq!(zone_id(text), None, "{text:?}");
        }
    }

    #[test]
    fn unblocking_removes_the_mark_and_keeps_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("setup");
        fs::write(&file, b"content").unwrap();
        let missing = unblock(&file).unwrap_err();
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
        // On NTFS this writes a stream; elsewhere a sibling file of that name.
        fs::write(stream_path(&file, ZONE_STREAM), b"[ZoneTransfer]\nZoneId=3").unwrap();
        unblock(&file).unwrap();
        assert!(fs::read(stream_path(&file, ZONE_STREAM)).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"content");
        assert!(unblock(&dir.path().join("gone")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_unblocked() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(dir.path().join("target"), &link).unwrap();
        assert_eq!(
            unblock(&link).unwrap_err().kind(),
            io::ErrorKind::Unsupported
        );
    }
}
