//! Text decoding for the preview pane: pure functions over the head of a file.

use super::TextEncoding;

/// Bytes at the start of a file inspected for NULs to tell binary from text.
const BINARY_SNIFF: usize = 8 * 1024;

/// The encoding announced by a byte order mark and the length of that mark; plain UTF-8 has none.
pub fn detect_bom(bytes: &[u8]) -> (TextEncoding, usize) {
    match bytes {
        [0xFF, 0xFE, ..] => (TextEncoding::Utf16Le, 2),
        [0xFE, 0xFF, ..] => (TextEncoding::Utf16Be, 2),
        [0xEF, 0xBB, 0xBF, ..] => (TextEncoding::Utf8Bom, 3),
        _ => (TextEncoding::Utf8, 0),
    }
}

/// True if a NUL byte appears in the first 8 KiB.
pub fn is_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(BINARY_SNIFF)].contains(&0)
}

/// Decodes `bytes` by their byte order mark, falling back to lossy UTF-8.
pub fn decode_text(bytes: &[u8]) -> (String, TextEncoding) {
    let (encoding, bom) = detect_bom(bytes);
    let body = &bytes[bom..];
    let text = match encoding {
        TextEncoding::Utf16Le => decode_utf16(body, u16::from_le_bytes),
        TextEncoding::Utf16Be => decode_utf16(body, u16::from_be_bytes),
        TextEncoding::Utf8 | TextEncoding::Utf8Bom => String::from_utf8_lossy(body).into_owned(),
    };
    (text, encoding)
}

fn decode_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|b| unit(*b));
    char::decode_utf16(units)
        .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// Drops a code point cut in half by truncating the file, so the cut does not show as garbage.
pub fn trim_partial(bytes: &[u8]) -> &[u8] {
    match detect_bom(bytes).0 {
        TextEncoding::Utf16Le => trim_utf16(bytes, u16::from_le_bytes),
        TextEncoding::Utf16Be => trim_utf16(bytes, u16::from_be_bytes),
        TextEncoding::Utf8 | TextEncoding::Utf8Bom => trim_utf8(bytes),
    }
}

fn trim_utf8(bytes: &[u8]) -> &[u8] {
    match std::str::from_utf8(bytes) {
        Err(e) if e.error_len().is_none() => &bytes[..e.valid_up_to()],
        _ => bytes,
    }
}

fn trim_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> &[u8] {
    let even = &bytes[..bytes.len() & !1];
    match even.last_chunk::<2>() {
        Some(last) if (0xD800..0xDC00).contains(&unit([last[0], last[1]])) => {
            &even[..even.len() - 2]
        }
        _ => even,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(units: &[u16], bom: [u8; 2], le: bool) -> Vec<u8> {
        let mut out = bom.to_vec();
        for u in units {
            out.extend(if le { u.to_le_bytes() } else { u.to_be_bytes() });
        }
        out
    }

    #[test]
    fn detects_each_byte_order_mark() {
        assert_eq!(detect_bom(b"hi"), (TextEncoding::Utf8, 0));
        assert_eq!(detect_bom(b"\xEF\xBB\xBFhi"), (TextEncoding::Utf8Bom, 3));
        assert_eq!(detect_bom(b"\xFF\xFEh\0"), (TextEncoding::Utf16Le, 2));
        assert_eq!(detect_bom(b"\xFE\xFF\0h"), (TextEncoding::Utf16Be, 2));
        assert_eq!(detect_bom(b""), (TextEncoding::Utf8, 0));
    }

    #[test]
    fn utf8_bom_is_stripped() {
        let (text, enc) = decode_text(b"\xEF\xBB\xBFhello");
        assert_eq!((text.as_str(), enc), ("hello", TextEncoding::Utf8Bom));
    }

    #[test]
    fn plain_utf8_decodes_lossily() {
        let (text, enc) = decode_text(b"caf\xC3\xA9 \xFF");
        assert_eq!((text.as_str(), enc), ("café \u{FFFD}", TextEncoding::Utf8));
    }

    #[test]
    fn utf16_both_endians_with_surrogate_pair() {
        let units: Vec<u16> = "a\u{1F600}b".encode_utf16().collect();
        for (bom, le, enc) in [
            ([0xFF, 0xFE], true, TextEncoding::Utf16Le),
            ([0xFE, 0xFF], false, TextEncoding::Utf16Be),
        ] {
            let (text, got) = decode_text(&utf16(&units, bom, le));
            assert_eq!((text.as_str(), got), ("a\u{1F600}b", enc));
        }
    }

    #[test]
    fn utf16_lone_surrogate_and_odd_byte() {
        let mut bytes = utf16(&[0x61, 0xD800, 0x62], [0xFF, 0xFE], true);
        bytes.push(0x7A);
        assert_eq!(decode_text(&bytes).0, "a\u{FFFD}b");
    }

    #[test]
    fn nul_in_head_is_binary_but_not_beyond_the_sniff_window() {
        assert!(is_binary(b"ab\0cd"));
        assert!(!is_binary(b"abcd"));
        let mut late = vec![b'a'; BINARY_SNIFF];
        late.push(0);
        assert!(!is_binary(&late));
    }

    #[test]
    fn truncation_does_not_split_a_utf8_char() {
        let bytes = "ab\u{20AC}".as_bytes();
        assert_eq!(trim_partial(&bytes[..bytes.len() - 1]), b"ab");
        assert_eq!(trim_partial(bytes), bytes);
        assert_eq!(trim_partial(b"ab\xFFcd"), b"ab\xFFcd");
    }

    #[test]
    fn truncation_does_not_split_a_utf16_pair() {
        let units: Vec<u16> = "a\u{1F600}".encode_utf16().collect();
        let full = utf16(&units, [0xFF, 0xFE], true);
        let cut = &full[..full.len() - 2];
        assert_eq!(decode_text(trim_partial(cut)).0, "a");
        assert_eq!(
            trim_partial(&full[..full.len() - 1]),
            &full[..full.len() - 4]
        );
        assert_eq!(trim_partial(&full), &full[..]);
        let be = utf16(&units, [0xFE, 0xFF], false);
        assert_eq!(trim_partial(&be[..be.len() - 2]), &be[..4]);
    }
}
