//! What macOS knows about one entry beyond the portable metadata. Pure, so it is tested everywhere.

use super::plist::string_array;
use super::{ApplyReport, ModeChange, Xattr};
use crate::walk::WalkControl;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// `UF_IMMUTABLE`, "Locked" in the Finder.
pub const FLAG_LOCKED: u32 = 0x2;
/// `UF_HIDDEN`.
pub const FLAG_HIDDEN: u32 = 0x8000;
pub const QUARANTINE: &str = "com.apple.quarantine";
const WHERE_FROMS: &str = "com.apple.metadata:kMDItemWhereFroms";
const TAGS: &str = "com.apple.metadata:_kMDItemUserTags";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MacMeta {
    /// The `st_flags` of the entry itself.
    pub flags: u32,
    /// The uniform type identifier.
    pub type_id: Option<String>,
    pub volume: Option<MacVolume>,
    pub where_from: Vec<String>,
    pub tags: Vec<String>,
    pub quarantine: Option<Quarantine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacVolume {
    pub name: Option<String>,
    pub mount_point: PathBuf,
}

/// The download mark. Empty fields where the attribute does not say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quarantine {
    pub agent: Option<String>,
    pub time: Option<SystemTime>,
}

impl MacMeta {
    /// Moves the attributes shown by name out of `xattrs`; ones that cannot be decoded stay.
    pub fn take_xattrs(&mut self, xattrs: &mut Vec<Xattr>) {
        xattrs.retain(|xattr| !self.take(xattr));
    }

    fn take(&mut self, xattr: &Xattr) -> bool {
        let strings = || string_array(&xattr.value);
        match xattr.name.as_str() {
            QUARANTINE => self.quarantine = Some(parse_quarantine(&xattr.value)),
            WHERE_FROMS => match strings() {
                Some(found) => self.where_from = non_empty(found.into_iter()),
                None => return false,
            },
            TAGS => match strings() {
                Some(found) => self.tags = non_empty(found.iter().map(|tag| tag_name(tag))),
                None => return false,
            },
            _ => return false,
        }
        true
    }
}

fn non_empty(strings: impl Iterator<Item = String>) -> Vec<String> {
    strings.filter(|text| !text.is_empty()).collect()
}

/// A tag is stored as its name, then a line break and the number of its colour.
fn tag_name(tag: &str) -> String {
    tag.split('\n').next().unwrap_or_default().to_owned()
}

/// `flags;hex seconds since 1970;application;event id`.
fn parse_quarantine(value: &[u8]) -> Quarantine {
    let text = String::from_utf8_lossy(value);
    let mut fields = text.trim_end_matches('\0').split(';').skip(1);
    let seconds = fields
        .next()
        .and_then(|hex| u32::from_str_radix(hex, 16).ok());
    let time = seconds
        .filter(|&seconds| seconds > 0)
        .map(|seconds| UNIX_EPOCH + Duration::from_secs(seconds.into()));
    let agent = fields.next().filter(|agent| !agent.is_empty());
    Quarantine {
        agent: agent.map(str::to_owned),
        time,
    }
}

/// The name of the volume mounted at `mount_point`. `volumes` are the entries of `/Volumes`
/// with what they link to; the startup volume is only named there.
pub fn volume_name(
    mount_point: &Path,
    mut volumes: impl Iterator<Item = (String, PathBuf)>,
) -> Option<String> {
    if let Some(name) = mount_point.file_name() {
        return Some(name.to_string_lossy().into_owned());
    }
    volumes
        .find(|(_, target)| target == mount_point)
        .map(|(name, _)| name)
}

/// The system calls behind a flag change. Implementations act on the entry itself.
pub trait FlagStore {
    fn flags(&self, path: &Path) -> io::Result<u32>;
    fn set_flags(&self, path: &Path, flags: u32) -> io::Result<()>;
}

/// Sets and clears flag bits of `paths` (never of their content), collecting failures.
pub fn apply_flags_with(
    store: &dyn FlagStore,
    paths: &[PathBuf],
    change: ModeChange,
    control: &WalkControl,
) -> ApplyReport {
    let mut report = ApplyReport::default();
    for path in paths.iter().take_while(|_| !control.is_cancelled()) {
        match change_flags(store, path, change) {
            Ok(changed) => report.changed += u64::from(changed),
            Err(error) => report.fail(path.clone(), error),
        }
    }
    report
}

fn change_flags(store: &dyn FlagStore, path: &Path, change: ModeChange) -> io::Result<bool> {
    let now = store.flags(path)?;
    // Not `ModeChange::apply`: that keeps permission bits only.
    let wanted = (now | change.set) & !change.clear;
    if wanted == now {
        return Ok(false);
    }
    store.set_flags(path, wanted).map(|()| true)
}

#[cfg(test)]
mod tests;
