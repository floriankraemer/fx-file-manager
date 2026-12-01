//! Unix permission bits as text.

use crate::listing::EntryKind;

/// `drwxr-sr-t`: type letter, then the nine bits with set-id and sticky folded into execute.
pub fn symbolic(kind: EntryKind, mode: u32) -> String {
    let prefix = match kind {
        EntryKind::Dir => 'd',
        EntryKind::Symlink => 'l',
        EntryKind::File => '-',
        EntryKind::Other => '?',
    };
    let classes = [(6, 0o4000, 's'), (3, 0o2000, 's'), (0, 0o1000, 't')];
    let bits = classes
        .into_iter()
        .flat_map(|(shift, special, letter)| triplet(mode >> shift, mode & special != 0, letter));
    std::iter::once(prefix).chain(bits).collect()
}

fn triplet(bits: u32, special: bool, letter: char) -> [char; 3] {
    let flag = |bit: u32, c: char| if bits & bit != 0 { c } else { '-' };
    let execute = match (bits & 1 != 0, special) {
        (true, true) => letter,
        (false, true) => letter.to_ascii_uppercase(),
        (true, false) => 'x',
        (false, false) => '-',
    };
    [flag(4, 'r'), flag(2, 'w'), execute]
}

/// Four octal digits including the special bits, e.g. `0755`.
pub fn octal(mode: u32) -> String {
    format!("{:04o}", mode & 0o7777)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbolic_shows_each_bit_in_its_place() {
        for (mode, text) in [
            (0o000, "----------"),
            (0o400, "-r--------"),
            (0o200, "--w-------"),
            (0o100, "---x------"),
            (0o040, "----r-----"),
            (0o020, "-----w----"),
            (0o010, "------x---"),
            (0o004, "-------r--"),
            (0o002, "--------w-"),
            (0o001, "---------x"),
            (0o755, "-rwxr-xr-x"),
        ] {
            assert_eq!(symbolic(EntryKind::File, mode), text, "{mode:o}");
        }
    }

    #[test]
    fn special_bits_are_lower_case_only_with_execute() {
        assert_eq!(symbolic(EntryKind::File, 0o7777), "-rwsrwsrwt");
        assert_eq!(symbolic(EntryKind::File, 0o7000), "---S--S--T");
        assert_eq!(symbolic(EntryKind::File, 0o4000), "---S------");
        assert_eq!(symbolic(EntryKind::File, 0o2000), "------S---");
        assert_eq!(symbolic(EntryKind::File, 0o1000), "---------T");
    }

    #[test]
    fn the_type_letter_follows_the_kind() {
        for (kind, letter) in [
            (EntryKind::Dir, 'd'),
            (EntryKind::Symlink, 'l'),
            (EntryKind::File, '-'),
            (EntryKind::Other, '?'),
        ] {
            assert!(symbolic(kind, 0).starts_with(letter));
        }
    }

    #[test]
    fn octal_keeps_special_bits_and_drops_the_type() {
        assert_eq!(octal(0o100_755), "0755");
        assert_eq!(octal(0o041_777), "1777");
        assert_eq!(octal(0), "0000");
    }
}
