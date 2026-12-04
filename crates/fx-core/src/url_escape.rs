//! Percent-escaping of one path segment inside a location URL, so a remote name survives the round trip through text.

use crate::location_error::LocationError;
use std::fmt::Write;

fn needs_escape(c: char) -> bool {
    matches!(c, '%' | '/' | '\\') || c.is_control()
}

pub(crate) fn escape_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for c in segment.chars() {
        if !needs_escape(c) {
            out.push(c);
            continue;
        }
        let mut utf8 = [0; 4];
        for byte in c.encode_utf8(&mut utf8).bytes() {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

pub(crate) fn unescape_segment(text: &str) -> Result<String, LocationError> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'%' {
            out.push(bytes[at]);
            at += 1;
            continue;
        }
        out.push(hex_byte(bytes.get(at + 1..at + 3))?);
        at += 3;
    }
    String::from_utf8(out).map_err(|_| LocationError::InvalidEscape)
}

fn hex_byte(digits: Option<&[u8]>) -> Result<u8, LocationError> {
    let digits = digits
        .filter(|pair| pair.iter().all(u8::is_ascii_hexdigit))
        .ok_or(LocationError::InvalidEscape)?;
    let text = std::str::from_utf8(digits).map_err(|_| LocationError::InvalidEscape)?;
    u8::from_str_radix(text, 16).map_err(|_| LocationError::InvalidEscape)
}
