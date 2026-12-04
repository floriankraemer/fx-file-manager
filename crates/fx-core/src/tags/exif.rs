use super::{clean, has_extension};
use ::exif::{Exif, In, Reader, Tag, Value};
use std::fs::File;
use std::io::{self, BufReader};
use std::path::Path;

const EXTENSIONS: [&str; 8] = ["jpg", "jpeg", "tif", "tiff", "dng", "cr2", "nef", "arw"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExifTags {
    /// `DateTimeOriginal`, as the camera wrote it (no time zone).
    pub date_taken: Option<DateTime>,
    pub camera: Option<String>,
}

/// Reads the EXIF block of a JPEG or TIFF-based file; `None` for other extensions (not opened) and
/// for files without readable EXIF. Only the bytes up to the EXIF block are read.
pub fn read_exif(path: &Path) -> io::Result<Option<ExifTags>> {
    if !has_extension(path, &EXTENSIONS) {
        return Ok(None);
    }
    let mut reader = BufReader::new(File::open(path)?);
    Ok(Reader::new()
        .read_from_container(&mut reader)
        .ok()
        .map(|exif| tags(&exif)))
}

fn tags(exif: &Exif) -> ExifTags {
    ExifTags {
        date_taken: ascii(exif, Tag::DateTimeOriginal).and_then(|text| date_time(&text)),
        camera: ascii(exif, Tag::Model).and_then(|text| clean(&text)),
    }
}

fn ascii(exif: &Exif, tag: Tag) -> Option<String> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(values) => Some(String::from_utf8_lossy(values.first()?).into_owned()),
        _ => None,
    }
}

fn date_time(text: &str) -> Option<DateTime> {
    let parsed = ::exif::DateTime::from_ascii(text.as_bytes()).ok()?;
    Some(DateTime {
        year: parsed.year,
        month: parsed.month,
        day: parsed.day,
        hour: parsed.hour,
        minute: parsed.minute,
        second: parsed.second,
    })
}
