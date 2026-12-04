use super::*;
use std::fs;

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend(value.to_be_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend(value.to_be_bytes());
}

fn ascii_entry(out: &mut Vec<u8>, tag: u16, len: usize, offset: u32) {
    push_u16(out, tag);
    push_u16(out, 2);
    push_u32(out, len as u32);
    push_u32(out, offset);
}

/// A JPEG that is only an APP1 EXIF segment (big endian TIFF): Model in IFD0, DateTimeOriginal in the EXIF IFD.
fn jpeg_with_exif(model: &str, date: &str) -> Vec<u8> {
    let model = [model.as_bytes(), &[0]].concat();
    let date = [date.as_bytes(), &[0]].concat();
    let ifd0_len = 2 + 2 * 12 + 4;
    let model_at = 8 + ifd0_len;
    let exif_ifd_at = (model_at + model.len()).next_multiple_of(2);
    let date_at = exif_ifd_at + 2 + 12 + 4;

    let mut tiff = b"MM\0*".to_vec();
    push_u32(&mut tiff, 8);
    push_u16(&mut tiff, 2);
    ascii_entry(&mut tiff, 0x0110, model.len(), model_at as u32);
    push_u16(&mut tiff, 0x8769);
    push_u16(&mut tiff, 4);
    push_u32(&mut tiff, 1);
    push_u32(&mut tiff, exif_ifd_at as u32);
    push_u32(&mut tiff, 0);
    tiff.extend(&model);
    tiff.resize(exif_ifd_at, 0);
    push_u16(&mut tiff, 1);
    ascii_entry(&mut tiff, 0x9003, date.len(), date_at as u32);
    push_u32(&mut tiff, 0);
    tiff.extend(&date);

    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
    push_u16(&mut jpeg, (2 + 6 + tiff.len()) as u16);
    jpeg.extend(b"Exif\0\0");
    jpeg.extend(tiff);
    jpeg.extend([0xFF, 0xD9]);
    jpeg
}

fn text_frame(id: &str, text: &str) -> Vec<u8> {
    let mut frame = id.as_bytes().to_vec();
    push_u32(&mut frame, text.len() as u32 + 1);
    frame.extend([0, 0, 0]);
    frame.extend(text.as_bytes());
    frame
}

fn syncsafe(size: usize) -> [u8; 4] {
    [
        (size >> 21 & 0x7F) as u8,
        (size >> 14 & 0x7F) as u8,
        (size >> 7 & 0x7F) as u8,
        (size & 0x7F) as u8,
    ]
}

fn mp3_with_id3v2() -> Vec<u8> {
    let frames: Vec<u8> = [
        ("TPE1", "The Artist"),
        ("TALB", "The Album"),
        ("TIT2", "The Title"),
        ("TRCK", "3/12"),
        ("TYER", "2001"),
    ]
    .iter()
    .flat_map(|(id, text)| text_frame(id, text))
    .collect();
    let mut mp3 = b"ID3\x03\x00\x00".to_vec();
    mp3.extend(syncsafe(frames.len()));
    mp3.extend(frames);
    mp3.extend([0xFF, 0xFB, 0x90, 0x00].repeat(64));
    mp3
}

fn padded(text: &str, len: usize) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(len, 0);
    bytes
}

fn mp3_with_id3v1() -> Vec<u8> {
    let mut mp3 = [0xFF, 0xFB, 0x90, 0x00].repeat(64);
    mp3.extend(b"TAG");
    mp3.extend(padded("Old Title", 30));
    mp3.extend(padded("Old Artist", 30));
    mp3.extend(padded("Old Album", 30));
    mp3.extend(b"1999");
    mp3.extend(padded("", 28));
    mp3.extend([0, 7, 0]);
    mp3
}

fn write_file(name: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    fs::write(&path, bytes).unwrap();
    (dir, path)
}

#[test]
fn exif_date_taken_and_camera_are_read_from_a_jpeg() {
    let (_dir, path) = write_file("a.JPG", &jpeg_with_exif("Test Cam", "2023:05:17 13:45:09"));
    let tags = read_exif(&path).unwrap().unwrap();
    assert_eq!(
        tags.date_taken,
        Some(DateTime {
            year: 2023,
            month: 5,
            day: 17,
            hour: 13,
            minute: 45,
            second: 9
        })
    );
    assert_eq!(tags.camera.as_deref(), Some("Test Cam"));
}

#[test]
fn exif_is_not_read_from_other_extensions_or_garbage() {
    let (_dir, png) = write_file("a.png", &jpeg_with_exif("Cam", "2023:05:17 13:45:09"));
    assert_eq!(read_exif(&png).unwrap(), None);
    let (_dir, garbage) = write_file("b.jpg", b"not a jpeg at all");
    assert_eq!(read_exif(&garbage).unwrap(), None);
    assert!(read_exif(&garbage.with_file_name("missing.jpg")).is_err());
}

#[test]
fn id3v2_frames_are_read() {
    let (_dir, path) = write_file("a.mp3", &mp3_with_id3v2());
    let tags = read_id3(&path).unwrap().unwrap();
    assert_eq!(tags.artist.as_deref(), Some("The Artist"));
    assert_eq!(tags.album.as_deref(), Some("The Album"));
    assert_eq!(tags.title.as_deref(), Some("The Title"));
    assert_eq!(tags.track, Some(3));
    assert_eq!(tags.year, Some(2001));
}

#[test]
fn id3v1_trailer_is_the_fallback() {
    let (_dir, path) = write_file("a.MP3", &mp3_with_id3v1());
    let tags = read_id3(&path).unwrap().unwrap();
    assert_eq!(tags.artist.as_deref(), Some("Old Artist"));
    assert_eq!(tags.album.as_deref(), Some("Old Album"));
    assert_eq!(tags.title.as_deref(), Some("Old Title"));
    assert_eq!(tags.track, Some(7));
    assert_eq!(tags.year, Some(1999));
}

#[test]
fn id3_is_none_without_a_tag_or_for_other_extensions() {
    let (_dir, bare) = write_file("a.mp3", &[0xFF, 0xFB, 0x90, 0x00].repeat(300));
    assert_eq!(read_id3(&bare).unwrap(), None);
    let (_dir, other) = write_file("a.flac", &mp3_with_id3v2());
    assert_eq!(read_id3(&other).unwrap(), None);
}
