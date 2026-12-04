//! Header-only readers for the tags a bulk rename can use: EXIF and ID3.

mod exif;
mod id3;

pub use exif::{DateTime, ExifTags, read_exif};
pub use id3::{Id3Tags, read_id3};

#[cfg(test)]
mod tests;

use std::ffi::OsStr;
use std::path::Path;

fn has_extension(path: &Path, accepted: &[&str]) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ext| accepted.iter().any(|a| ext.eq_ignore_ascii_case(a)))
}

fn clean(text: &str) -> Option<String> {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!text.is_empty()).then(|| text.to_owned())
}
