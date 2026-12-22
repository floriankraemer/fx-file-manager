//! Which part of a name a rename changes, for highlighting.

use std::ops::Range;

/// The byte ranges of `old` and `new` left once their common prefix and suffix are cut off.
pub fn changed_ranges(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let prefix: usize = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let suffix: usize = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    (prefix..old.len() - suffix, prefix..new.len() - suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed<'a>(old: &'a str, new: &'a str) -> (&'a str, &'a str) {
        let (a, b) = changed_ranges(old, new);
        (&old[a], &new[b])
    }

    #[test]
    fn common_prefix_and_suffix_are_cut_off() {
        assert_eq!(
            changed("img_001.jpg", "img_holiday.jpg"),
            ("001", "holiday")
        );
        assert_eq!(changed("a.txt", "a.txt"), ("", ""));
        assert_eq!(changed("a.txt", "b.md"), ("a.txt", "b.md"));
    }

    #[test]
    fn prefix_and_suffix_never_overlap() {
        assert_eq!(changed("aa", "aaa"), ("", "a"));
        assert_eq!(changed("aaa", "a"), ("aa", ""));
    }

    #[test]
    fn ranges_fall_on_char_boundaries() {
        assert_eq!(changed("xäy", "xöy"), ("ä", "ö"));
    }
}
