//! Reading archives: one description of an entry for zip and tar.

use super::format::Format;
use super::time;
use crate::listing::EntryKind;
use flate2::read::MultiGzDecoder;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;
use std::time::SystemTime;
use zip::ZipArchive;
use zip::extra_fields::ExtraField;
use zip::read::{ZipFile, ZipFileEntry};

const TYPE_MASK: u32 = 0o170_000;
const TYPE_SYMLINK: u32 = 0o120_000;
const TYPE_REGULAR: u32 = 0o100_000;

/// One entry as the archive describes it. `name` is untrusted.
pub(super) struct RawEntry {
    pub(super) name: Vec<u8>,
    /// `Other` covers hardlinks, devices and FIFOs.
    pub(super) kind: EntryKind,
    pub(super) size: u64,
    pub(super) mtime: Option<SystemTime>,
    pub(super) mode: Option<u32>,
}

impl RawEntry {
    /// `tar -C dir .` records the folder itself.
    pub(super) fn is_root(&self) -> bool {
        matches!(self.name.as_slice(), b"." | b"./")
    }
}

/// A readable error for content that does not match its extension, or is cut off.
pub(super) fn invalid(format: Format, e: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("not a valid {} archive: {e}", format.extension()),
    )
}

/// Reads the central directory only.
pub(super) fn open_zip(path: &Path) -> io::Result<ZipArchive<BufReader<File>>> {
    let file = BufReader::new(File::open(path)?);
    ZipArchive::new(file).map_err(|e| invalid(Format::Zip, e))
}

pub(super) fn zip_entry(entry: &ZipFileEntry<'_>) -> RawEntry {
    // Many tools write UTF-8 without flagging it; only what is not UTF-8 is taken as code page 437.
    let name = match std::str::from_utf8(entry.name_raw()) {
        Ok(utf8) => utf8.as_bytes().to_vec(),
        Err(_) => entry.name().map_or_else(
            |_| entry.name_raw().to_vec(),
            |n| n.into_owned().into_bytes(),
        ),
    };
    let mode = entry.unix_mode();
    let kind = match mode.map_or(0, |m| m & TYPE_MASK) {
        TYPE_SYMLINK => EntryKind::Symlink,
        _ if entry.is_dir() => EntryKind::Dir,
        0 | TYPE_REGULAR => EntryKind::File,
        _ => EntryKind::Other,
    };
    RawEntry {
        name,
        kind,
        size: entry.size(),
        mtime: zip_mtime(entry),
        mode,
    }
}

/// The MS-DOS time of the central directory.
fn zip_mtime(entry: &ZipFileEntry<'_>) -> Option<SystemTime> {
    let t = entry.last_modified()?;
    time::from_civil((
        t.year(),
        t.month(),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
    ))
}

/// The exact UTC time, if recorded. Needs the local header, so only extraction asks for it.
pub(super) fn exact_zip_mtime<R: Read>(file: &ZipFile<'_, R>) -> Option<SystemTime> {
    let secs = file.extra_data_fields().find_map(|field| match field {
        ExtraField::ExtendedTimestamp(t) => t.mod_time(),
        _ => None,
    })?;
    time::from_unix_secs(u64::from(secs))
}

/// The uncompressed tar stream of a compressed or plain tar file.
pub(super) fn decoder(format: Format, file: impl Read + 'static) -> io::Result<Box<dyn Read>> {
    let file = BufReader::new(file);
    Ok(match format {
        Format::TarGz => Box::new(MultiGzDecoder::new(file)),
        Format::TarZst => Box::new(zstd::Decoder::with_buffer(file)?),
        Format::Tar | Format::Zip => Box::new(file),
    })
}

pub(super) fn tar_entry<R: Read>(entry: &tar::Entry<'_, R>) -> RawEntry {
    use tar::EntryType as T;
    let header = entry.header();
    let name = entry.path_bytes().into_owned();
    let kind = match header.entry_type() {
        T::Directory => EntryKind::Dir,
        // Pre-POSIX tars mark folders by a trailing slash only.
        T::Regular if name.ends_with(b"/") => EntryKind::Dir,
        T::Regular | T::Continuous | T::GNUSparse => EntryKind::File,
        T::Symlink => EntryKind::Symlink,
        _ => EntryKind::Other,
    };
    RawEntry {
        name,
        kind,
        size: entry.size(),
        mtime: header.mtime().ok().and_then(time::from_unix_secs),
        mode: header.mode().ok(),
    }
}
