//! Everything (voidtools) over its WM_COPYDATA IPC, speaking the `EVERYTHING_IPC_QUERY2` /
//! `EVERYTHING_IPC_LIST2` wire format of the Everything SDK (`everything_ipc.h`) directly.
//! The wire format is plain functions and compiles on every OS; the window plumbing is Windows only.

use crate::query::SearchQuery;

pub const WINDOW_CLASS: &str = "EVERYTHING_TASKBAR_NOTIFICATION";
pub const COPYDATA_QUERY2W: usize = 18;
pub const MATCH_CASE: u32 = 0x1;
pub const REQUEST_FULL_PATH_AND_NAME: u32 = 0x4;
pub const SORT_NAME_ASCENDING: u32 = 1;
const QUERY2_HEADER_LEN: usize = 7 * 4;
const LIST2_HEADER_LEN: usize = 5 * 4;
const ITEM2_LEN: usize = 2 * 4;
pub const FOLDER: u32 = 0x1;

/// `EVERYTHING_IPC_QUERY2`: seven little-endian DWORDs, then the NUL-terminated UTF-16 search.
pub struct Query2<'a> {
    pub reply_hwnd: u32,
    pub reply_message: u32,
    pub search_flags: u32,
    pub offset: u32,
    pub max_results: u32,
    pub search: &'a str,
}

pub fn encode_query2(q: &Query2<'_>) -> Vec<u8> {
    let header = [
        q.reply_hwnd,
        q.reply_message,
        q.search_flags,
        q.offset,
        q.max_results,
        REQUEST_FULL_PATH_AND_NAME,
        SORT_NAME_ASCENDING,
    ];
    let mut out = Vec::with_capacity(QUERY2_HEADER_LEN + 2 * (q.search.len() + 1));
    for word in header {
        out.extend(word.to_le_bytes());
    }
    for unit in q.search.encode_utf16().chain([0]) {
        out.extend(unit.to_le_bytes());
    }
    out
}

/// One `EVERYTHING_IPC_LIST2` reply page.
#[derive(Debug, PartialEq, Eq)]
pub struct ListPage {
    /// Matches in the whole database, not only in this page.
    pub total: u32,
    /// Full paths as UTF-16 code units, with the item's `FOLDER` flag.
    pub items: Vec<(Vec<u16>, bool)>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TruncatedReply;

fn word(buf: &[u8], at: usize) -> Option<u32> {
    let bytes = buf.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// Header (`totitems numitems offset request_flags sort_type`), `numitems` ITEM2 records
/// (`flags data_offset`), and per item at `data_offset` a DWORD length in characters followed by
/// that many UTF-16 units and a NUL. Only the full path is requested, so each item has one string.
pub fn parse_list2(buf: &[u8]) -> Result<ListPage, TruncatedReply> {
    let total = word(buf, 0).ok_or(TruncatedReply)?;
    let count = word(buf, 4).ok_or(TruncatedReply)? as usize;
    let mut items = Vec::new();
    for i in 0..count {
        let at = LIST2_HEADER_LEN + i * ITEM2_LEN;
        let flags = word(buf, at).ok_or(TruncatedReply)?;
        let data = word(buf, at + 4).ok_or(TruncatedReply)? as usize;
        items.push((utf16_at(buf, data)?, flags & FOLDER != 0));
    }
    Ok(ListPage { total, items })
}

fn utf16_at(buf: &[u8], at: usize) -> Result<Vec<u16>, TruncatedReply> {
    let len = word(buf, at).ok_or(TruncatedReply)? as usize;
    let start = at + 4;
    let end = len
        .checked_mul(2)
        .and_then(|n| start.checked_add(n))
        .ok_or(TruncatedReply)?;
    let bytes = buf.get(start..end).ok_or(TruncatedReply)?;
    Ok(bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect())
}

pub fn search_flags(query: &SearchQuery) -> u32 {
    if query.options().case_sensitive {
        MATCH_CASE
    } else {
        0
    }
}

/// Everything syntax used only as pre-filter: the root as a path term, then the name term;
/// `SearchQuery::matches` decides. A relative-path glob becomes one whole-path wildcard term.
pub fn search_text(root: &str, query: &SearchQuery) -> String {
    let prefix = format!("{}\\", root.trim_end_matches(['\\', '/']));
    let text = String::from_utf8_lossy(query.pattern_bytes());
    if query.matches_relative() {
        return quoted(&format!("{prefix}{}", text.replace('/', "\\")));
    }
    if text.is_empty() {
        return quoted(&prefix);
    }
    format!("{} {}", quoted(&prefix), quoted(&text))
}

fn quoted(term: &str) -> String {
    format!("\"{}\"", term.replace('"', "\"\""))
}

/// A UNC or mapped network root is not in Everything's NTFS index.
pub fn is_indexable_root(root: &str) -> bool {
    !root.starts_with("\\\\")
}

#[cfg(windows)]
mod ipc;
#[cfg(windows)]
pub use ipc::EverythingEngine;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{GlobScope, SearchOptions};

    pub(super) fn list2(total: u32, items: &[(u32, &str)]) -> Vec<u8> {
        let mut out = Vec::new();
        for w in [total, items.len() as u32, 0, REQUEST_FULL_PATH_AND_NAME, 1] {
            out.extend(w.to_le_bytes());
        }
        let mut data = Vec::new();
        let base = LIST2_HEADER_LEN + items.len() * ITEM2_LEN;
        for (flags, path) in items {
            out.extend(flags.to_le_bytes());
            out.extend(((base + data.len()) as u32).to_le_bytes());
            let units: Vec<u16> = path.encode_utf16().collect();
            data.extend((units.len() as u32).to_le_bytes());
            for u in units.iter().chain([&0]) {
                data.extend(u.to_le_bytes());
            }
        }
        out.extend(data);
        out
    }

    #[test]
    fn parses_items_and_folder_flags() {
        let buf = list2(7, &[(0, "C:\\r\\a.txt"), (FOLDER, "C:\\r\\日本")]);
        let page = parse_list2(&buf).unwrap();
        assert_eq!(page.total, 7);
        let paths: Vec<_> = page
            .items
            .iter()
            .map(|(p, folder)| (String::from_utf16(p).unwrap(), *folder))
            .collect();
        assert_eq!(
            paths,
            [
                ("C:\\r\\a.txt".to_string(), false),
                ("C:\\r\\日本".to_string(), true)
            ]
        );
    }

    #[test]
    fn truncated_replies_are_rejected_not_panicked_on() {
        let buf = list2(1, &[(0, "C:\\x")]);
        for cut in [0, 7, 19, 25, buf.len() - 3] {
            assert_eq!(parse_list2(&buf[..cut]), Err(TruncatedReply), "cut {cut}");
        }
    }

    #[test]
    fn query2_layout_is_seven_dwords_then_nul_terminated_utf16() {
        let q = Query2 {
            reply_hwnd: 0x11,
            reply_message: 0x22,
            search_flags: MATCH_CASE,
            offset: 5,
            max_results: 9,
            search: "ab",
        };
        let bytes = encode_query2(&q);
        assert_eq!(bytes.len(), 28 + 6);
        assert_eq!(word(&bytes, 0), Some(0x11));
        assert_eq!(word(&bytes, 12), Some(5));
        assert_eq!(word(&bytes, 20), Some(REQUEST_FULL_PATH_AND_NAME));
        assert_eq!(&bytes[28..], [b'a', 0, b'b', 0, 0, 0]);
    }

    #[test]
    fn search_text_combines_root_and_name_terms() {
        let q = |t: &str, scope| {
            let options = SearchOptions {
                scope,
                ..SearchOptions::default()
            };
            search_text("C:\\Users\\x\\", &SearchQuery::new(t, options))
        };
        assert_eq!(q("Rep", GlobScope::Name), "\"C:\\Users\\x\\\" \"rep\"");
        assert_eq!(q("*.rs", GlobScope::Name), "\"C:\\Users\\x\\\" \"*.rs\"");
        assert_eq!(q("", GlobScope::Name), "\"C:\\Users\\x\\\"");
        assert_eq!(
            q("a/*.md", GlobScope::RelativePath),
            "\"C:\\Users\\x\\a\\*.md\""
        );
        assert!(!is_indexable_root("\\\\server\\share"));
    }
}
