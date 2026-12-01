//! What a permission change asks for and what came of it. Pure; applying it is per OS.

use std::io;
use std::path::PathBuf;

/// The bits `chmod` writes: rwx for three classes, set-id and sticky.
pub const PERMISSION_BITS: u32 = 0o7777;

/// Only the named bits change; every other bit stays as each entry has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModeChange {
    pub set: u32,
    pub clear: u32,
}

impl ModeChange {
    pub fn apply(self, mode: u32) -> u32 {
        (mode | self.set) & !self.clear & PERMISSION_BITS
    }

    pub fn is_empty(self) -> bool {
        self.set == 0 && self.clear == 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PermissionChange {
    pub mode: ModeChange,
    pub group: Option<u32>,
    /// Also everything inside folders.
    pub recursive: bool,
}

/// A folder lies deeper than a recursive change goes; its content was left alone.
#[derive(Debug)]
pub struct TooDeep;

impl std::fmt::Display for TooDeep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("folders are nested too deeply")
    }
}

impl std::error::Error for TooDeep {}

#[derive(Debug, Default)]
pub struct ApplyReport {
    pub changed: u64,
    pub failed: u64,
    pub first_failure: Option<(PathBuf, io::Error)>,
}

impl ApplyReport {
    pub(super) fn fail(&mut self, path: PathBuf, error: io::Error) {
        self.failed += 1;
        self.first_failure.get_or_insert((path, error));
    }
}

/// Who is asking: decides what may be changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub uid: u32,
    /// The user's own groups with their names.
    pub groups: Vec<(u32, Option<String>)>,
}

impl Identity {
    /// Only the owner may change permissions; root may change anyone's.
    pub fn may_change(&self, owner: u32) -> bool {
        self.uid == owner || self.uid == 0
    }
}

/// Three or four octal digits, e.g. `755` or `2775`.
pub fn parse_octal(text: &str) -> Option<u32> {
    let digits = text.bytes().all(|b| (b'0'..=b'7').contains(&b));
    if !digits || !(3..=4).contains(&text.len()) {
        return None;
    }
    u32::from_str_radix(text, 8).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_named_bits_change() {
        let change = ModeChange {
            set: 0o020,
            clear: 0o004,
        };
        assert_eq!(change.apply(0o100_644), 0o660);
        assert_eq!(change.apply(0o4711), 0o4731);
        assert_eq!(ModeChange::default().apply(0o100_755), 0o755);
    }

    #[test]
    fn a_change_is_empty_only_without_bits() {
        assert!(ModeChange::default().is_empty());
        assert!(!ModeChange { set: 1, clear: 0 }.is_empty());
        assert!(!ModeChange { set: 0, clear: 1 }.is_empty());
    }

    #[test]
    fn octal_text_of_three_or_four_digits_is_read() {
        assert_eq!(parse_octal("755"), Some(0o755));
        assert_eq!(parse_octal("0000"), Some(0));
        assert_eq!(parse_octal("7777"), Some(0o7777));
    }

    #[test]
    fn anything_else_is_not_octal() {
        for text in ["", "7", "75", "00755", "758", "rwx", "+755", " 755", "75 "] {
            assert_eq!(parse_octal(text), None, "{text:?}");
        }
    }

    #[test]
    fn the_first_failure_is_kept_and_all_are_counted() {
        let mut report = ApplyReport::default();
        report.fail("a".into(), io::ErrorKind::NotFound.into());
        report.fail("b".into(), io::ErrorKind::PermissionDenied.into());
        let (path, error) = report.first_failure.unwrap();
        assert_eq!((report.failed, report.changed), (2, 0));
        assert_eq!(path, PathBuf::from("a"));
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn the_owner_and_root_may_change() {
        let user = |uid| Identity {
            uid,
            groups: Vec::new(),
        };
        assert!(user(1000).may_change(1000));
        assert!(!user(1000).may_change(0));
        assert!(user(0).may_change(1000));
    }
}
