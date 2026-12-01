//! What Windows knows about one entry beyond the portable metadata.

use super::{Dacl, Sid, Stream};

pub const ATTRIBUTE_READONLY: u32 = 0x1;
pub const ATTRIBUTE_HIDDEN: u32 = 0x2;
pub const ATTRIBUTE_SYSTEM: u32 = 0x4;
pub const ATTRIBUTE_ARCHIVE: u32 = 0x20;
pub const ATTRIBUTE_NOT_INDEXED: u32 = 0x2000;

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
