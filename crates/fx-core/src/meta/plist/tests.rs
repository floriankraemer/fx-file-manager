use super::*;

/// A list holding an array of the given encoded objects, with one byte offsets and references.
pub(in super::super) fn list_of(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut data = MAGIC.to_vec();
    let mut offsets = vec![data.len() as u8];
    data.push(ARRAY << 4 | objects.len() as u8);
    data.extend(1..=objects.len() as u8);
    for object in objects {
        offsets.push(data.len() as u8);
        data.extend(object);
    }
    let table = data.len() as u64;
    data.extend(&offsets);
    data.extend([0, 0, 0, 0, 0, 0, 1, 1]);
    data.extend((offsets.len() as u64).to_be_bytes());
    data.extend(0u64.to_be_bytes());
    data.extend(table.to_be_bytes());
    data
}

pub(in super::super) fn ascii(text: &str) -> Vec<u8> {
    let mut object = match text.len() {
        short @ 0..15 => vec![ASCII << 4 | short as u8],
        long => vec![ASCII << 4 | 0xF, 0x10, long as u8],
    };
    object.extend(text.bytes());
    object
}

#[test]
fn ascii_long_and_utf16_strings_are_read() {
    let long = "https://example.org/a/long/address";
    let mut utf16 = vec![UTF16 << 4 | 2];
    utf16.extend("Ü€".encode_utf16().flat_map(u16::to_be_bytes));
    let data = list_of(&[ascii("Work\n6"), ascii(long), utf16]);
    let strings = string_array(&data).unwrap();
    assert_eq!(strings, ["Work\n6", long, "Ü€"]);
    assert_eq!(string_array(&list_of(&[])), Some(Vec::new()));
}

#[test]
fn anything_but_a_whole_string_array_is_refused() {
    let good = list_of(&[ascii("a")]);
    assert!(string_array(&good).is_some());
    for len in 0..good.len() {
        assert_eq!(string_array(&good[..len]), None, "cut at {len}");
    }
    assert_eq!(string_array(b"<?xml version=\"1.0\"?><plist/>"), None);
    assert_eq!(string_array(&list_of(&[vec![0x10, 7]])), None, "a number");
    let long_count = list_of(&[vec![ASCII << 4 | 0xF, 0x50]]);
    assert_eq!(string_array(&long_count), None);
}

#[test]
fn hostile_sizes_and_offsets_are_refused_without_panicking() {
    let good = list_of(&[ascii("a")]);
    for at in 0..good.len() {
        for value in [0x00, 0x0F, 0x5F, 0xAF, 0xFF] {
            let mut bad = good.clone();
            bad[at] = value;
            // Whatever comes out, it must come out.
            let _ = string_array(&bad);
        }
    }
    let huge = [0xAF, 0x13, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
    let mut data = MAGIC.to_vec();
    data.extend(huge);
    let table = data.len() as u64;
    data.extend([8, 0, 0, 0, 0, 0, 0, 1, 1]);
    data.extend(1u64.to_be_bytes());
    data.extend(0u64.to_be_bytes());
    data.extend(table.to_be_bytes());
    assert_eq!(string_array(&data), None);
}

/// An array of `count` references to one string.
fn repeated(count: u8, kind: u8) -> Vec<u8> {
    let mut data = MAGIC.to_vec();
    data.extend([kind << 4 | 0xF, 0x10, count]);
    data.extend(std::iter::repeat_n(1, usize::from(count)));
    let string = data.len() as u8;
    data.extend(ascii("a"));
    let table = data.len() as u64;
    data.extend([8, string]);
    data.extend([0, 0, 0, 0, 0, 0, 1, 1]);
    data.extend(2u64.to_be_bytes());
    data.extend(0u64.to_be_bytes());
    data.extend(table.to_be_bytes());
    data
}

#[test]
fn only_arrays_of_up_to_the_limit_are_read() {
    let read = |count, kind| string_array(&repeated(count, kind)).map(|s| s.len());
    let limit = MAX_STRINGS as u8;
    assert_eq!(read(limit, ARRAY), Some(MAX_STRINGS));
    assert_eq!(read(limit + 1, ARRAY), None);
    assert_eq!(read(2, 0xC), None, "a set");
}

#[test]
fn a_count_of_two_bytes_is_read() {
    let text = "x".repeat(300);
    let mut long = vec![ASCII << 4 | 0xF, 0x11, 1, 44];
    long.extend(text.bytes());
    assert_eq!(string_array(&list_of(&[long])), Some(vec![text]));
}
