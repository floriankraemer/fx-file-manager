//! The `file://` lists X11 programs exchange for clipboard and drag and drop.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

/// `text/uri-list` body: one percent-encoded `file://` URI per line, each ended by CRLF.
pub fn encode(paths: &[PathBuf]) -> Vec<u8> {
    let mut out = Vec::new();
    for path in paths {
        out.extend_from_slice(&uri(path.as_os_str()));
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// One `file://` URI.
pub fn uri(path: &OsStr) -> Vec<u8> {
    let mut out = b"file://".to_vec();
    for &byte in path.as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            out.push(byte);
        } else {
            out.extend_from_slice(format!("%{byte:02X}").as_bytes());
        }
    }
    out
}

/// The local paths among the lines of `list`; other lines are skipped.
pub fn decode(list: &[u8]) -> Vec<PathBuf> {
    list.split(|&b| b == b'\n')
        .filter_map(|line| line.trim_ascii_end().strip_prefix(b"file://"))
        .map(|rest| rest.strip_prefix(b"localhost").unwrap_or(rest))
        .filter(|path| path.starts_with(b"/"))
        .map(|path| PathBuf::from(OsString::from_vec(percent_decode(path))))
        .collect()
}

fn percent_decode(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some((&byte, tail)) = rest.split_first() {
        let escaped = (byte == b'%').then(|| hex_byte(tail)).flatten();
        out.push(escaped.unwrap_or(byte));
        rest = if escaped.is_some() { &tail[2..] } else { tail };
    }
    out
}

fn hex_byte(text: &[u8]) -> Option<u8> {
    let digits = std::str::from_utf8(text.get(..2)?).ok()?;
    u8::from_str_radix(digits, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_each_path_on_its_own_line() {
        let paths = [PathBuf::from("/a b/é.txt"), PathBuf::from("/x")];
        let list = String::from_utf8(encode(&paths)).unwrap();
        assert_eq!(list, "file:///a%20b/%C3%A9.txt\r\nfile:///x\r\n");
    }

    #[test]
    fn decodes_what_other_programs_write() {
        let list = b"# comment\r\nfile:///a%20b/%c3%a9\nfile://localhost/x\nfile://host/y\nhttp://z\nfile:///100%";
        let expected = ["/a b/é", "/x", "/100%"].map(PathBuf::from);
        assert_eq!(decode(list), expected);
    }

    #[test]
    fn names_that_are_not_utf8_survive() {
        let paths = [PathBuf::from(OsString::from_vec(b"/\xff%".to_vec()))];
        assert_eq!(decode(&encode(&paths)), paths);
    }
}
