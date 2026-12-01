//! Pure rules of the path bar: what the typed text refers to and which folders to suggest for it.

use fx_core::natural_cmp;
use std::ffi::OsString;
use std::ops::Range;
use std::path::{Component, Path, PathBuf, is_separator};

/// At most this many suggestions are offered.
const SUGGESTIONS_MAX: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SuggestionCaption {
    Recent,
    FolderIn(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestionRow {
    pub path: PathBuf,
    /// The folder's name; the whole path for a root.
    pub name: String,
    pub is_recent: bool,
    /// The bytes of `name` that the typed text matched.
    pub matched: Option<Range<usize>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathSuggestions {
    pub caption: SuggestionCaption,
    pub rows: Vec<SuggestionRow>,
    /// The folder is still being read, so empty `rows` do not mean there is nothing.
    pub loading: bool,
}

/// A subfolder of the folder being typed in.
#[derive(Debug)]
pub(crate) struct Folder {
    pub(crate) name: OsString,
    pub(crate) hidden: bool,
}

/// Trimmed and without surrounding quotes, as pasted paths often have them.
/// A lone opening `"` is dropped too, since the closing one may not be typed yet.
fn clean(typed: &str) -> &str {
    let text = typed.trim();
    if let Some(rest) = text.strip_prefix('"') {
        return rest.strip_suffix('"').unwrap_or(rest).trim();
    }
    let single = text.strip_prefix('\'').and_then(|t| t.strip_suffix('\''));
    single.map_or(text, str::trim)
}

/// The folder that `typed` names, relative text counting from `current`. `None` when nothing is typed.
pub(crate) fn typed_path(typed: &str, current: &Path) -> Option<PathBuf> {
    let text = clean(typed);
    (!text.is_empty()).then(|| resolve(current, text))
}

/// Splits `typed` into the folder to list and the beginning of a name in it.
pub(crate) fn split(typed: &str, current: &Path) -> (PathBuf, String) {
    let text = clean(typed);
    let end = text
        .rfind(is_separator)
        .map_or_else(|| drive_end(text), |at| at + 1);
    let (folder, leaf) = text.split_at(end);
    (resolve(current, folder), leaf.to_owned())
}

/// The length of a leading drive such as `C:`, which only Windows has.
fn drive_end(text: &str) -> usize {
    let bytes = text.as_bytes();
    let drive =
        cfg!(windows) && bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if drive { 2 } else { 0 }
}

/// Joins `text` onto `current` and folds `.` and `..` away without touching the disk.
fn resolve(current: &Path, text: &str) -> PathBuf {
    // A bare or drive-relative "C:" means the drive's root here, not its working directory.
    let (drive, rest) = text.split_at(drive_end(text));
    let joined = if drive.is_empty() {
        current.join(rest)
    } else {
        Path::new(&format!("{drive}\\")).join(rest.trim_start_matches(is_separator))
    };
    let mut normal = PathBuf::new();
    for part in joined.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                normal.pop();
            }
            other => normal.push(other),
        }
    }
    normal
}

/// The recent folders other than `current`, newest first.
pub(crate) fn recent_rows(recent: &[PathBuf], current: &Path) -> Vec<SuggestionRow> {
    recent
        .iter()
        .filter(|path| *path != current)
        .take(SUGGESTIONS_MAX)
        .map(|path| SuggestionRow {
            name: path.file_name().map_or_else(
                || path.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            ),
            path: path.clone(),
            is_recent: true,
            matched: None,
        })
        .collect()
}

struct Candidate<'a> {
    folder: &'a Folder,
    name: String,
    matched: Range<usize>,
    /// Position in the recent folders; `usize::MAX` when not recent.
    recency: usize,
}

impl Candidate<'_> {
    fn order(&self, other: &Self) -> std::cmp::Ordering {
        (self.matched.start > 0, self.recency)
            .cmp(&(other.matched.start > 0, other.recency))
            .then_with(|| natural_cmp(self.name.as_bytes(), other.name.as_bytes()))
            .then_with(|| self.name.cmp(&other.name))
    }
}

/// The folders in `parent` whose name contains `leaf`, ignoring case: names starting with it first,
/// and within both groups the recently visited first, then by name.
/// Hidden folders need `show_hidden` or a `leaf` starting with a dot.
pub(crate) fn rank(
    parent: &Path,
    folders: &[Folder],
    leaf: &str,
    show_hidden: bool,
    recent: &[PathBuf],
) -> Vec<SuggestionRow> {
    let show_hidden = show_hidden || leaf.starts_with('.');
    let recent_here: Vec<_> = recent
        .iter()
        .enumerate()
        .filter(|(_, path)| path.parent() == Some(parent))
        .filter_map(|(at, path)| Some((path.file_name()?, at)))
        .collect();
    let candidate = |folder| candidate(folder, leaf, &recent_here);
    let mut found: Vec<Candidate> = folders
        .iter()
        .filter(|folder| show_hidden || !folder.hidden)
        .filter_map(candidate)
        .collect();
    found.sort_by(Candidate::order);
    found.truncate(SUGGESTIONS_MAX);
    found
        .into_iter()
        .map(|found| SuggestionRow {
            path: parent.join(&found.folder.name),
            is_recent: found.recency != usize::MAX,
            matched: (!found.matched.is_empty()).then_some(found.matched),
            name: found.name,
        })
        .collect()
}

fn candidate<'a>(
    folder: &'a Folder,
    leaf: &str,
    recent_here: &[(&std::ffi::OsStr, usize)],
) -> Option<Candidate<'a>> {
    let name = folder.name.to_string_lossy().into_owned();
    let matched = find_ignoring_case(&name, leaf)?;
    let recency = recent_here
        .iter()
        .find(|(recent, _)| *recent == folder.name)
        .map_or(usize::MAX, |&(_, at)| at);
    Some(Candidate {
        folder,
        name,
        matched,
        recency,
    })
}

/// The first place `needle` occurs in `name`, as bytes of `name` (lowercasing can change lengths).
fn find_ignoring_case(name: &str, needle: &str) -> Option<Range<usize>> {
    if needle.is_empty() {
        return Some(0..0);
    }
    name.char_indices()
        .find_map(|(start, _)| Some(start..start + prefix_len(&name[start..], needle)?))
}

/// How many bytes at the start of `text` equal `needle`, ignoring case.
fn prefix_len(text: &str, needle: &str) -> Option<usize> {
    let mut wanted = needle.chars().flat_map(char::to_lowercase).peekable();
    for (at, c) in text.char_indices() {
        if wanted.peek().is_none() {
            return Some(at);
        }
        if !c.to_lowercase().all(|lower| wanted.next() == Some(lower)) {
            return None;
        }
    }
    wanted.peek().is_none().then_some(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> PathBuf {
        PathBuf::from(if cfg!(windows) {
            r"C:\home\me"
        } else {
            "/home/me"
        })
    }

    fn folders(names: &[&str]) -> Vec<Folder> {
        names
            .iter()
            .map(|name| Folder {
                name: name.into(),
                hidden: name.starts_with('.'),
            })
            .collect()
    }

    fn ranked(names: &[&str], leaf: &str, show_hidden: bool, recent: &[&str]) -> Vec<String> {
        let recent: Vec<PathBuf> = recent.iter().map(|name| here().join(name)).collect();
        rank(&here(), &folders(names), leaf, show_hidden, &recent)
            .into_iter()
            .map(|row| row.name)
            .collect()
    }

    #[test]
    fn splits_into_folder_and_leaf() {
        let me = here();
        let up = me.parent().unwrap().to_path_buf();
        for (typed, folder, leaf) in [
            ("", me.clone(), ""),
            ("   ", me.clone(), ""),
            ("Doc", me.clone(), "Doc"),
            (".con", me.clone(), ".con"),
            ("sub/", me.join("sub"), ""),
            ("sub/de", me.join("sub"), "de"),
            ("./sub/de", me.join("sub"), "de"),
            ("../x", up.clone(), "x"),
            ("sub/../", me.clone(), ""),
            ("\"sub/de\"", me.join("sub"), "de"),
            ("\"sub/de", me.join("sub"), "de"),
            (" 'sub/de' ", me.join("sub"), "de"),
            ("'tis", me.clone(), "'tis"),
        ] {
            assert_eq!(split(typed, &me), (folder, leaf.to_owned()), "{typed:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn unix_paths_have_only_forward_slashes() {
        let split = |typed| split(typed, &here());
        assert_eq!(split("/"), ("/".into(), String::new()));
        assert_eq!(split("/us"), ("/".into(), "us".into()));
        assert_eq!(split("/usr/lib/"), ("/usr/lib".into(), String::new()));
        assert_eq!(split(r"a\b"), (here(), r"a\b".into()));
        assert_eq!(split("C:"), (here(), "C:".into()));
    }

    #[cfg(windows)]
    #[test]
    fn windows_drives_and_both_separators() {
        let split = |typed| split(typed, &here());
        assert_eq!(split("D:"), (r"D:\".into(), String::new()));
        assert_eq!(split("D:fo"), (r"D:\".into(), "fo".into()));
        assert_eq!(split(r"D:\a\b"), (r"D:\a".into(), "b".into()));
        assert_eq!(split("D:/a/b"), (r"D:\a".into(), "b".into()));
        assert_eq!(split(r"\Win"), (r"C:\".into(), "Win".into()));
        assert_eq!(typed_path("D:", &here()), Some(r"D:\".into()));
    }

    #[test]
    fn typed_text_resolves_against_the_current_folder() {
        assert_eq!(
            typed_path(" \"a/b/\" ", &here()),
            Some(here().join("a").join("b"))
        );
        assert_eq!(typed_path("\"\"", &here()), None);
    }

    #[test]
    fn starting_matches_come_first_then_recent_then_by_name() {
        let names = ["xdoc", "Docs10", "docs2", "Adoc", "DOCZ", "other"];
        assert_eq!(
            ranked(&names, "dOc", false, &["DOCZ", "xdoc"]),
            ["DOCZ", "docs2", "Docs10", "xdoc", "Adoc"]
        );
    }

    #[test]
    fn recency_orders_recent_folders_among_themselves() {
        assert_eq!(
            ranked(&["a", "b", "c"], "", false, &["c", "b"]),
            ["c", "b", "a"]
        );
    }

    #[test]
    fn hidden_folders_need_the_setting_or_a_leading_dot() {
        let names = [".git", "a.git"];
        assert_eq!(ranked(&names, "git", false, &[]), ["a.git"]);
        assert_eq!(ranked(&names, "git", true, &[]), [".git", "a.git"]);
        assert_eq!(ranked(&names, ".g", false, &[]), [".git", "a.git"]);
    }

    #[test]
    fn at_most_ten_rows() {
        let names: Vec<String> = (0..15).map(|i| format!("d{i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        assert_eq!(ranked(&names, "d", false, &[]).len(), 10);
        let recent: Vec<PathBuf> = (0..15).map(|i| here().join(format!("d{i}"))).collect();
        let rows = recent_rows(&recent, &recent[0]);
        assert_eq!((rows.len(), &rows[0].path), (10, &recent[1]));
    }

    #[test]
    fn rows_carry_the_path_and_matched_bytes() {
        let recent = [here().join("Über")];
        let row = &rank(&here(), &folders(&["Über"]), "BE", false, &recent)[0];
        assert_eq!(row.path, here().join("Über"));
        assert_eq!(row.matched, Some(2..4));
        assert!(row.is_recent);
        let row = &rank(&here(), &folders(&["a"]), "", false, &[])[0];
        assert_eq!((row.matched.clone(), row.is_recent), (None, false));
        assert_eq!(find_ignoring_case("xİy", "i\u{307}"), Some(1..3));
        assert_eq!(find_ignoring_case("ab", "abc"), None);
    }
}
