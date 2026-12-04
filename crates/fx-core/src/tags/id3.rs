use super::{clean, has_extension};
use ::id3::{Tag, TagLike, v1};
use std::fs::File;
use std::io::{self, BufReader};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Id3Tags {
    pub artist: Option<String>,
    pub album: Option<String>,
    pub title: Option<String>,
    pub track: Option<u32>,
    pub year: Option<i32>,
}

/// Reads the ID3v2 tag of an MP3 file, falling back to ID3v1 (the last 128 bytes); `None` for other
/// extensions (not opened) and for files without a tag.
pub fn read_id3(path: &Path) -> io::Result<Option<Id3Tags>> {
    if !has_extension(path, &["mp3"]) {
        return Ok(None);
    }
    let mut file = BufReader::new(File::open(path)?);
    if let Ok(tag) = Tag::read_from2(&mut file) {
        return Ok(Some(from_tag(&tag)));
    }
    Ok(v1::Tag::read_from(file.into_inner())
        .ok()
        .map(|tag| from_tag(&tag.into())))
}

fn from_tag(tag: &Tag) -> Id3Tags {
    Id3Tags {
        artist: tag.artist().and_then(clean),
        album: tag.album().and_then(clean),
        title: tag.title().and_then(clean),
        track: tag.track(),
        year: tag.year(),
    }
}
