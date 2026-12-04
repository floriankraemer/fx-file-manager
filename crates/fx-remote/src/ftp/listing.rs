//! Directory listings and single-entry lookups: MLSD/MLST when the server has them, LIST otherwise.

use std::ffi::OsStr;
use std::time::{SystemTime, UNIX_EPOCH};

use fx_core::{EntryKind, FsError, FsResult, Listing};
use suppaftp::list::{File, ListParser};

use super::connect::Session;
use super::error::from_ftp;
use super::paths::split;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Meta {
    pub kind: EntryKind,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RawEntry {
    pub name: String,
    pub meta: Meta,
}

fn kind_of(file: &File) -> EntryKind {
    if file.is_directory() {
        EntryKind::Dir
    } else if file.is_symlink() {
        EntryKind::Symlink
    } else if file.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    }
}

fn meta_of(file: &File) -> Meta {
    let kind = kind_of(file);
    Meta {
        kind,
        size: (kind == EntryKind::File)
            .then(|| u64::try_from(file.size()).ok())
            .flatten(),
        modified: Some(file.modified()).filter(|time| *time != UNIX_EPOCH),
    }
}

/// Names that cannot be addressed again are dropped: dot entries, nested paths, control characters
/// and names that were not UTF-8 (the lossy decoding leaves U+FFFD behind).
fn is_listable(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && !name.contains(['/', '\u{FFFD}'])
        && !name.chars().any(char::is_control)
}

fn is_folder_marker(line: &str) -> bool {
    let facts = line.to_ascii_lowercase();
    facts.contains("type=cdir;") || facts.contains("type=pdir;")
}

fn parse_line(line: &str, machine_readable: bool) -> Option<RawEntry> {
    if machine_readable && is_folder_marker(line) {
        return None;
    }
    let file = if machine_readable {
        ListParser::parse_mlsd(line)
    } else {
        File::try_from(line)
    }
    .ok()?;
    is_listable(file.name()).then(|| RawEntry {
        name: file.name().to_owned(),
        meta: meta_of(&file),
    })
}

pub(super) fn parse_listing(lines: &[String], machine_readable: bool) -> Vec<RawEntry> {
    lines
        .iter()
        .filter_map(|line| parse_line(line, machine_readable))
        .collect()
}

pub(super) fn to_listing(entries: &[RawEntry]) -> FsResult<Listing> {
    let mut listing = Listing::default();
    for entry in entries {
        let hidden = entry.name.starts_with('.');
        listing.push(OsStr::new(&entry.name), entry.meta.kind, hidden, 0)?;
        if let Some(pushed) = listing.entries.last_mut() {
            pushed.size = entry.meta.size;
            pushed.modified = entry.meta.modified;
        }
    }
    Ok(listing)
}

impl Session {
    pub(super) fn list_dir(&mut self, dir: &str) -> FsResult<Vec<RawEntry>> {
        if self.mlsd {
            match self.ftp.mlsd(Some(dir)).map_err(from_ftp) {
                Ok(lines) => return Ok(parse_listing(&lines, true)),
                Err(FsError::Unsupported) => self.mlsd = false,
                Err(e) => return Err(e),
            }
        }
        let lines = self.ftp.list(Some(dir)).map_err(from_ftp)?;
        Ok(parse_listing(&lines, false))
    }

    /// What is at `path`, or `None` when nothing is.
    pub(super) fn entry(&mut self, path: &str) -> FsResult<Option<Meta>> {
        if self.mlst
            && let Some(found) = self.entry_by_mlst(path)?
        {
            return Ok(found);
        }
        self.entry_by_listing(path)
    }

    /// `None` when the server turned out not to support MLST; then the caller falls back to listing.
    fn entry_by_mlst(&mut self, path: &str) -> FsResult<Option<Option<Meta>>> {
        match self.ftp.mlst(Some(path)).map_err(from_ftp) {
            Ok(line) => Ok(Some(
                ListParser::parse_mlst(&line)
                    .ok()
                    .map(|file| meta_of(&file)),
            )),
            Err(FsError::NotFound) => Ok(Some(None)),
            Err(FsError::Unsupported) => {
                self.mlst = false;
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    fn entry_by_listing(&mut self, path: &str) -> FsResult<Option<Meta>> {
        let (parent, name) = split(path);
        match self.list_dir(parent) {
            Ok(entries) => Ok(entries
                .into_iter()
                .find(|entry| entry.name == name)
                .map(|entry| entry.meta)),
            Err(FsError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }
}
