//! Directory listings and single-entry lookups: MLSD/MLST when the server has them, LIST otherwise.

use std::borrow::Cow;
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

/// RFC 3659 puts a space before every MLSD name; the parser would take a line without one for a file.
fn parse_mlsd_line(line: &str) -> Option<File> {
    if !line.starts_with(' ') && !line.contains("; ") {
        return None;
    }
    ListParser::parse_mlsd(line).ok()
}

/// Only the two LIST formats: `File::try_from` also falls back to MLST, which accepts any text.
fn parse_list_line(line: &str) -> Option<File> {
    let line = without_access_marker(line);
    ListParser::parse_posix(&line)
        .or_else(|_| ListParser::parse_dos(&line))
        .ok()
}

/// `ls` appends `.`, `+` or `@` to the permissions of entries with a security context or attributes.
fn without_access_marker(line: &str) -> Cow<'_, str> {
    if !matches!(line.as_bytes().get(10), Some(b'.' | b'+' | b'@')) {
        return Cow::Borrowed(line);
    }
    let mut plain = line.to_owned();
    plain.remove(10);
    Cow::Owned(plain)
}

fn parse_line(line: &str, machine_readable: bool) -> Option<RawEntry> {
    if machine_readable && is_folder_marker(line) {
        return None;
    }
    let file = if machine_readable {
        parse_mlsd_line(line)
    } else {
        parse_list_line(line)
    }?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|line| (*line).to_owned()).collect()
    }

    fn names(entries: &[RawEntry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.name.as_str()).collect()
    }

    #[test]
    fn mlsd_lists_files_and_folders_without_dot_entries() {
        let entries = parse_listing(
            &lines(&[
                "type=cdir;modify=20240102030405; .",
                "type=pdir;modify=20240102030405; ..",
                "type=file;size=12;modify=20240102030405; a b.txt",
                "type=dir;modify=20240102030405; sub",
            ]),
            true,
        );
        assert_eq!(names(&entries), ["a b.txt", "sub"]);
        assert_eq!(entries[0].meta.kind, EntryKind::File);
        assert_eq!(entries[0].meta.size, Some(12));
        assert!(entries[0].meta.modified.is_some());
        assert_eq!(entries[1].meta.kind, EntryKind::Dir);
        assert_eq!(entries[1].meta.size, None);
    }

    #[test]
    fn folder_markers_are_recognised_whatever_their_case() {
        assert!(parse_listing(&lines(&["Type=CDir;Modify=20240102030405; ."]), true).is_empty());
    }

    #[test]
    fn posix_listing_is_parsed() {
        let entries = parse_listing(
            &lines(&[
                "-rw-r--r-- 1 user group 1234 Jan  2 12:00 file.txt",
                "drwxr-xr-x 2 user group 4096 Jan  2  2020 dir",
                "lrwxrwxrwx 1 user group 5 Jan  2  2020 link -> target",
            ]),
            false,
        );
        assert_eq!(names(&entries), ["file.txt", "dir", "link"]);
        assert_eq!(entries[0].meta.size, Some(1234));
        assert_eq!(entries[1].meta.kind, EntryKind::Dir);
        assert_eq!(entries[2].meta.kind, EntryKind::Symlink);
    }

    #[test]
    fn dos_listing_is_parsed() {
        let entries = parse_listing(
            &lines(&[
                "01-02-24  03:04PM  1234 file.txt",
                "01-02-24  03:04PM  <DIR> folder",
            ]),
            false,
        );
        assert_eq!(names(&entries), ["file.txt", "folder"]);
        assert_eq!(entries[0].meta.size, Some(1234));
        assert_eq!(entries[1].meta.kind, EntryKind::Dir);
    }

    #[test]
    fn unparseable_lines_are_skipped() {
        for line in ["total 12", "total 0", "  ", ""] {
            let parsed = parse_listing(&lines(&[line]), false);
            assert!(parsed.is_empty(), "{line:?} -> {parsed:?}");
        }
        assert!(parse_listing(&lines(&[""]), true).is_empty());
    }

    #[test]
    fn server_chatter_is_not_taken_for_a_file() {
        let chatter = [
            "not a listing line",
            "220 Welcome to the server",
            "key=value;",
        ];
        for machine_readable in [true, false] {
            let parsed = parse_listing(&lines(&chatter), machine_readable);
            assert!(parsed.is_empty(), "{machine_readable}: {parsed:?}");
        }
    }

    #[test]
    fn posix_lines_with_an_access_list_marker_are_listed() {
        let entries = parse_listing(
            &lines(&[
                "-rw-r--r--. 1 user group 7 Jan  2  2020 selinux",
                "drwxr-xr-x+ 2 user group 4096 Jan  2  2020 acl",
                "-rw-r--r--@ 1 user group 7 Jan  2  2020 xattr",
            ]),
            false,
        );
        assert_eq!(names(&entries), ["selinux", "acl", "xattr"]);
    }

    #[test]
    fn names_that_cannot_be_addressed_again_are_dropped() {
        let entries = parse_listing(
            &lines(&[
                "type=file;size=1; bad\u{FFFD}name",
                "type=file;size=1; with\ttab",
                "type=file;size=1; ok",
            ]),
            true,
        );
        assert_eq!(names(&entries), ["ok"]);
    }

    #[test]
    fn dot_entries_in_a_posix_listing_are_dropped() {
        let entries = parse_listing(
            &lines(&[
                "drwxr-xr-x 2 u g 4096 Jan  2  2020 .",
                "drwxr-xr-x 2 u g 4096 Jan  2  2020 ..",
                "-rw-r--r-- 1 u g 1 Jan  2  2020 x",
            ]),
            false,
        );
        assert_eq!(names(&entries), ["x"]);
    }

    #[test]
    fn listing_marks_hidden_names_and_carries_metadata() {
        let entries = parse_listing(
            &lines(&[
                "type=file;size=7;modify=20240102030405; .env",
                "type=dir; src",
            ]),
            true,
        );
        let listing = to_listing(&entries).unwrap();
        assert_eq!(listing.len(), 2);
        assert!(listing.entries[0].hidden);
        assert!(!listing.entries[1].hidden);
        assert_eq!(listing.entries[0].size, Some(7));
        assert_eq!(listing.entries[0].modified, entries[0].meta.modified);
        assert_eq!(listing.name(&listing.entries[1]), "src");
    }
}
