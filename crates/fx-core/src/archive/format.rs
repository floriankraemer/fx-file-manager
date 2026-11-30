//! Which files are archives, and where a path crosses from the file system into one.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    Zip,
    Tar,
    TarGz,
    TarZst,
}

const SUFFIXES: [(&str, Format); 6] = [
    (".zip", Format::Zip),
    (".tar", Format::Tar),
    (".tar.gz", Format::TarGz),
    (".tgz", Format::TarGz),
    (".tar.zst", Format::TarZst),
    (".tzst", Format::TarZst),
];

impl Format {
    /// By file name alone, ASCII-case-insensitive.
    pub fn from_path(path: &Path) -> Option<Self> {
        let name = path.file_name()?.as_encoded_bytes();
        SUFFIXES.iter().find_map(|&(suffix, format)| {
            let stem = name.len().checked_sub(suffix.len()).filter(|&n| n > 0)?;
            name[stem..]
                .eq_ignore_ascii_case(suffix.as_bytes())
                .then_some(format)
        })
    }

    /// The usual extension, without the leading dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::TarZst => "tar.zst",
        }
    }
}

/// Splits a location into (archive file, path inside it; empty for its root). `None` for ordinary paths.
/// Only components named like an archive cost a `stat`, and a real folder of that name always wins.
pub fn split(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let ancestors: Vec<&Path> = path.ancestors().collect();
    let archive = ancestors.into_iter().rev().find(|p| is_archive_file(p))?;
    let inner = path.strip_prefix(archive).ok()?;
    Some((archive.to_path_buf(), inner.to_path_buf()))
}

fn is_archive_file(path: &Path) -> bool {
    Format::from_path(path).is_some() && fs::metadata(path).is_ok_and(|m| m.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_are_detected_by_extension() {
        for (name, format) in [
            ("a.zip", Some(Format::Zip)),
            ("a.ZIP", Some(Format::Zip)),
            ("a.tar", Some(Format::Tar)),
            ("a.tar.gz", Some(Format::TarGz)),
            ("a.TGZ", Some(Format::TarGz)),
            ("a.tar.zst", Some(Format::TarZst)),
            ("a.tzst", Some(Format::TarZst)),
            ("a.gz", None),
            ("a.7z", None),
            (".zip", None),
            ("zip", None),
        ] {
            assert_eq!(Format::from_path(Path::new(name)), format, "{name}");
        }
        for format in [Format::Zip, Format::Tar, Format::TarGz, Format::TarZst] {
            let name = format!("x.{}", format.extension());
            assert_eq!(Format::from_path(Path::new(&name)), Some(format));
        }
    }

    #[test]
    fn split_finds_the_first_archive_file_and_prefers_real_folders() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("a.zip");
        fs::write(&file, "").unwrap();
        let folder = t.path().join("dir.zip");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("b.tar"), "").unwrap();

        for (path, expected) in [
            (file.clone(), Some((file.clone(), PathBuf::new()))),
            (
                file.join("x/y.zip"),
                Some((file.clone(), PathBuf::from("x/y.zip"))),
            ),
            (folder.clone(), None),
            (
                folder.join("b.tar/c"),
                Some((folder.join("b.tar"), PathBuf::from("c"))),
            ),
            (t.path().join("missing.zip/x"), None),
            (t.path().join("plain"), None),
        ] {
            assert_eq!(split(&path), expected, "{}", path.display());
        }
    }
}
