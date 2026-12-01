//! Entry names are untrusted: everything that turns one into a path goes through [`safe_join`].

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 256;
/// Longer names cost more memory than any real tree needs.
const MAX_NAME_BYTES: usize = 4096;

/// The relative path of an entry name, or why it must not be used. `\\` counts as a separator.
pub(super) fn safe_join(name: &[u8]) -> Result<PathBuf, &'static str> {
    if name.len() > MAX_NAME_BYTES {
        return Err("name is too long");
    }
    if name.first().is_some_and(is_separator) {
        return Err("absolute path");
    }
    let mut out = PathBuf::new();
    for (depth, part) in parts(name).enumerate() {
        check_part(part, depth)?;
        out.push(os_string(part));
    }
    if out.as_os_str().is_empty() {
        return Err("empty name");
    }
    Ok(out)
}

fn is_separator(b: &u8) -> bool {
    matches!(b, b'/' | b'\\')
}

fn parts(name: &[u8]) -> impl Iterator<Item = &[u8]> {
    name.split(is_separator)
        .filter(|p| !matches!(*p, b"" | b"."))
}

/// Whether an unchecked name lies below `base` and, unless `selected` is empty, within one of those
/// entries. Judged by its leading components only, so a selective extraction can ignore the rest of
/// the archive before validating anything; what it lets through still goes to [`safe_join`].
pub(super) fn is_selected(name: &[u8], base: &Path, selected: &HashSet<&Path>) -> bool {
    let everything = base.as_os_str().is_empty() && selected.is_empty();
    if everything {
        return true;
    }
    if name.first().is_some_and(is_separator) {
        return false;
    }
    let mut parts = parts(name).take(MAX_DEPTH).map(os_string);
    let below = base
        .iter()
        .all(|folder| parts.next().is_some_and(|p| p == folder));
    if !below || selected.is_empty() {
        return below;
    }
    let mut rel = PathBuf::new();
    parts.any(|part| {
        rel.push(part);
        selected.contains(rel.as_path())
    })
}

fn check_part(part: &[u8], depth: usize) -> Result<(), &'static str> {
    if part == b".." {
        return Err("path leads outside the destination");
    }
    if depth >= MAX_DEPTH {
        return Err("path is nested too deeply");
    }
    if part.contains(&0) {
        return Err("name contains a NUL byte");
    }
    if depth == 0 && matches!(part, [letter, b':'] if letter.is_ascii_alphabetic()) {
        return Err("drive prefix");
    }
    if cfg!(windows) && !is_windows_name(part) {
        return Err("name is not allowed on Windows");
    }
    Ok(())
}

/// Windows strips trailing dots and spaces, reads `:` as a drive or stream, and maps device names.
fn is_windows_name(part: &[u8]) -> bool {
    let stem = part.split(|&b| b == b'.').next().unwrap_or(part);
    // "con .txt" is the console too.
    let stem = String::from_utf8_lossy(stem.trim_ascii_end()).to_ascii_lowercase();
    !(is_device(&stem) || part.contains(&b':') || part.ends_with(b".") || part.ends_with(b" "))
}

fn is_device(stem: &str) -> bool {
    const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
    let port = stem
        .strip_prefix("com")
        .or_else(|| stem.strip_prefix("lpt"));
    DEVICES.contains(&stem)
        || port.is_some_and(|n| {
            let mut chars = n.chars();
            matches!(chars.next(), Some('0'..='9' | '¹' | '²' | '³')) && chars.next().is_none()
        })
}

#[cfg(unix)]
fn os_string(bytes: &[u8]) -> OsString {
    std::os::unix::ffi::OsStringExt::from_vec(bytes.to_vec())
}

#[cfg(not(unix))]
fn os_string(bytes: &[u8]) -> OsString {
    String::from_utf8_lossy(bytes).into_owned().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn safe_names_become_relative_paths() {
        for (name, path) in [
            ("a", "a"),
            ("./a/b", "a/b"),
            ("a//b/", "a/b"),
            ("a\\b", "a/b"),
            ("a/..b", "a/..b"),
        ] {
            assert_eq!(
                safe_join(name.as_bytes()),
                Ok(Path::new(path).into()),
                "{name}"
            );
        }
    }

    #[test]
    fn escaping_names_are_rejected() {
        let deep = "d/".repeat(MAX_DEPTH + 1);
        for name in [
            "",
            ".",
            "./",
            "/etc/passwd",
            "\\\\server\\x",
            "..",
            "../a",
            "a/../../b",
            "a\\..\\b",
            "C:/x",
            "c:\\x",
            "a\0b",
            &deep,
        ] {
            assert!(safe_join(name.as_bytes()).is_err(), "{name:?}");
        }
        assert!(safe_join("d/".repeat(MAX_DEPTH).as_bytes()).is_ok());
    }

    #[test]
    fn windows_reserved_names() {
        for name in [
            "CON",
            "nul.txt",
            "com1",
            "LPT9.log",
            "a:b",
            "a.",
            "a ",
            "CONIN$",
            "conout$.txt",
            "COM¹",
            "com²",
            "LPT³.log",
            "con .txt",
            "COM1  .a",
        ] {
            assert!(!is_windows_name(name.as_bytes()), "{name}");
        }
        for name in ["console", "com", "com10", "com⁴", "a.b", ".hidden"] {
            assert!(is_windows_name(name.as_bytes()), "{name}");
        }
    }

    #[test]
    fn selection_is_judged_by_leading_components() {
        let selected = HashSet::from([Path::new("keep")]);
        for (name, wanted) in [
            ("d/keep", true),
            ("./d\\keep/x", true),
            ("d/keep/../../up", true),
            ("d/other", false),
            ("../d/keep", false),
            ("/d/keep", false),
        ] {
            let got = is_selected(name.as_bytes(), Path::new("d"), &selected);
            assert_eq!(got, wanted, "{name}");
        }
        assert!(is_selected(b"../up", Path::new(""), &HashSet::new()));
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_bytes_survive() {
        let path = safe_join(b"a\xff/b").unwrap();
        assert_eq!(path.as_os_str().as_encoded_bytes(), b"a\xff/b");
    }
}
