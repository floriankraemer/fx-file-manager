//! Entry names are untrusted: everything that turns one into a path goes through [`safe_join`].

use std::ffi::OsString;
use std::path::PathBuf;

const MAX_DEPTH: usize = 256;

/// The relative path of an entry name, or why it must not be used. `\\` counts as a separator.
pub(super) fn safe_join(name: &[u8]) -> Result<PathBuf, &'static str> {
    let name: Vec<u8> = name
        .iter()
        .map(|&b| if b == b'\\' { b'/' } else { b })
        .collect();
    if name.starts_with(b"/") {
        return Err("absolute path");
    }
    let mut out = PathBuf::new();
    let parts = name.split(|&b| b == b'/');
    for (depth, part) in parts.filter(|p| !matches!(*p, b"" | b".")).enumerate() {
        check_part(part, depth)?;
        out.push(os_string(part));
    }
    if out.as_os_str().is_empty() {
        return Err("empty name");
    }
    Ok(out)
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
    const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];
    let stem = part.split(|&b| b == b'.').next().unwrap_or(part);
    let device = DEVICES
        .iter()
        .any(|d| stem.eq_ignore_ascii_case(d.as_bytes()));
    let port = matches!(stem.to_ascii_lowercase().as_slice(),
        [b'c', b'o', b'm', n] | [b'l', b'p', b't', n] if n.is_ascii_digit());
    !(device || port || part.contains(&b':') || part.ends_with(b".") || part.ends_with(b" "))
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
        for name in ["CON", "nul.txt", "com1", "LPT9.log", "a:b", "a.", "a "] {
            assert!(!is_windows_name(name.as_bytes()), "{name}");
        }
        for name in ["console", "com", "a.b", ".hidden"] {
            assert!(is_windows_name(name.as_bytes()), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_bytes_survive() {
        let path = safe_join(b"a\xff/b").unwrap();
        assert_eq!(path.as_os_str().as_encoded_bytes(), b"a\xff/b");
    }
}
