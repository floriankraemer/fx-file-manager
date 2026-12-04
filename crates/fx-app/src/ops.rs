//! Disk-touching file operations. A `Job` runs on a worker thread and yields an `Outcome`; `Explorer` schedules jobs and applies outcomes.

use fx_core::rename_no_replace;
use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Error,
}

/// A one-line message for the UI, e.g. "Moved 3 items to trash" or "Could not delete foo: Permission denied".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub text: String,
}

impl Notice {
    pub(crate) fn info(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Info,
            text: text.into(),
        }
    }

    pub(crate) fn error(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Error,
            text: text.into(),
        }
    }
}

/// Why a new entry name is rejected. Existence is checked by the job, not here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameError {
    Empty,
    Separator,
    Dot,
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => crate::t("error.name_empty"),
            Self::Separator => crate::t("error.name_separator"),
            Self::Dot => crate::t("error.name_dot"),
        })
    }
}

/// Validates a single path component supplied by the user.
pub fn validate_name(name: &str) -> Result<(), NameError> {
    if name.trim().is_empty() {
        Err(NameError::Empty)
    } else if name == "." || name == ".." {
        Err(NameError::Dot)
    } else if name
        .chars()
        .any(|c| c == '/' || (cfg!(windows) && c == '\\'))
    {
        Err(NameError::Separator)
    } else {
        Ok(())
    }
}

/// `base`, or `base (2)`, `base (3)`, ... — the first name for which `is_free` holds.
pub(crate) fn unique_name(base: &str, is_free: impl Fn(&str) -> bool) -> String {
    if is_free(base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base} ({n})"))
        .find(|name| is_free(name))
        .expect("unbounded range")
}

/// Work for a worker thread. Paths are captured when the request is made, never row indices.
pub(crate) enum Job {
    Delete {
        paths: Vec<PathBuf>,
        permanent: bool,
    },
    Rename {
        from: PathBuf,
        to: PathBuf,
    },
    CreateFolder {
        path: PathBuf,
    },
    /// A delete, rename or new folder on a server, prepared by the caller.
    Remote(Box<dyn FnOnce() -> Outcome + Send>),
}

/// Result of a finished job, applied by `Explorer::poll`.
pub(crate) struct Outcome {
    pub notice: Notice,
    /// Directories whose listings may have changed.
    pub touched: Vec<PathBuf>,
    /// Entry to select once its folder reloads.
    pub created: Option<PathBuf>,
    /// Paths that no longer exist; tabs showing them or anything below move up.
    pub removed: Vec<PathBuf>,
}

impl Job {
    pub(crate) fn run(self) -> Outcome {
        match self {
            Self::Delete { paths, permanent } => {
                delete(&paths, permanent, |p| remove(p, permanent))
            }
            Self::Rename { from, to } => rename(&from, &to),
            Self::CreateFolder { path } => create_folder(path),
            Self::Remote(job) => job(),
        }
    }
}

/// Continues past per-item failures and reports the count plus the first error.
pub(crate) fn delete(
    paths: &[PathBuf],
    permanent: bool,
    remove: impl Fn(&Path) -> Result<(), String>,
) -> Outcome {
    let mut deleted = 0;
    let mut removed = Vec::new();
    let mut first_failure: Option<String> = None;
    let mut failed = 0;
    for path in paths {
        match remove(path) {
            Ok(()) => {
                deleted += 1;
                removed.push(path.clone());
            }
            Err(message) => {
                failed += 1;
                log::warn!(
                    "cannot {} {}: {message}",
                    if permanent { "delete" } else { "trash" },
                    path.display()
                );
                first_failure.get_or_insert_with(|| delete_failed(path, permanent, &message));
            }
        }
    }
    log_delete_summary(deleted, failed, permanent);
    let total = paths.len();
    let notice = match first_failure {
        None => Notice::info(crate::tn(
            if permanent {
                "notice.deleted"
            } else {
                "notice.trashed"
            },
            total as u64,
            &[],
        )),
        Some(first) if deleted == 0 && total == 1 => Notice::error(first),
        Some(first) if deleted == 0 => Notice::error(crate::tr(
            "notice.delete_all_failed",
            &[
                ("first", &first),
                ("failed", &failed.to_string()),
                ("total", &total.to_string()),
            ],
        )),
        Some(first) => Notice::error(crate::tr(
            if permanent {
                "notice.delete_partial"
            } else {
                "notice.trash_partial"
            },
            &[
                ("done", &deleted.to_string()),
                ("total", &total.to_string()),
                ("first", &first),
            ],
        )),
    };
    Outcome {
        notice,
        touched: parents(paths.iter().map(PathBuf::as_path)),
        created: None,
        removed,
    }
}

fn log_delete_summary(deleted: usize, failed: usize, permanent: bool) {
    if permanent {
        log::info!("permanently deleted {deleted} item(s), {failed} failed");
    } else {
        log::debug!("trashed {deleted} item(s), {failed} failed");
    }
}

fn delete_failed(path: &Path, permanent: bool, message: &str) -> String {
    let key = if permanent {
        "notice.delete_failed"
    } else {
        "notice.trash_failed"
    };
    crate::tr(key, &[("name", &display_name(path)), ("error", message)])
}

/// Permanent delete never follows a symlink: the link itself is removed and its target survives.
fn remove(path: &Path, permanent: bool) -> Result<(), String> {
    if !permanent {
        return trash::delete(path).map_err(|err| err.to_string());
    }
    let meta = fs::symlink_metadata(path).map_err(|err| plain(&err))?;
    let result = if meta.is_dir() {
        fs::remove_dir_all(path)
    } else if meta.file_type().is_symlink() {
        unlink_symlink(path)
    } else {
        fs::remove_file(path)
    };
    result.map_err(|err| plain(&err))
}

#[cfg(not(windows))]
fn unlink_symlink(path: &Path) -> io::Result<()> {
    fs::remove_file(path)
}

/// Windows needs `remove_dir` for links to directories. `metadata` follows the link, so this only tells us the kind and never touches the target.
#[cfg(windows)]
fn unlink_symlink(path: &Path) -> io::Result<()> {
    if fs::metadata(path).is_ok_and(|meta| meta.is_dir()) {
        fs::remove_dir(path)
    } else {
        fs::remove_file(path)
    }
}

fn rename(from: &Path, to: &Path) -> Outcome {
    rename_with(from, to, rename_no_replace)
}

pub(crate) fn rename_with(
    from: &Path,
    to: &Path,
    rename: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Outcome {
    let (from_name, to_name) = (display_name(from), display_name(to));
    let touched = parents([from, to]);
    let notice = match rename(from, to) {
        Ok(()) => Notice::info(crate::tr(
            "notice.renamed",
            &[("from", &from_name), ("to", &to_name)],
        )),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            Notice::error(crate::tr("notice.exists", &[("name", &to_name)]))
        }
        Err(err) => {
            log::warn!(
                "cannot rename {} to {}: {err}",
                from.display(),
                to.display()
            );
            Notice::error(crate::tr(
                "notice.rename_failed",
                &[("name", &from_name), ("error", &plain(&err))],
            ))
        }
    };
    Outcome {
        notice,
        touched,
        created: None,
        removed: Vec::new(),
    }
}

fn create_folder(path: PathBuf) -> Outcome {
    create_folder_with(path, |path| fs::create_dir(path))
}

pub(crate) fn create_folder_with(
    path: PathBuf,
    make: impl FnOnce(&Path) -> io::Result<()>,
) -> Outcome {
    let name = display_name(&path);
    let touched = parents([path.as_path()]);
    let created = make(&path);
    if let Err(err) = &created
        && err.kind() != io::ErrorKind::AlreadyExists
    {
        log::warn!("cannot create folder {}: {err}", path.display());
    }
    match created {
        Ok(()) => Outcome {
            notice: Notice::info(crate::tr("notice.folder_created", &[("name", &name)])),
            touched,
            created: Some(path),
            removed: Vec::new(),
        },
        Err(err) => Outcome {
            notice: Notice::error(if err.kind() == io::ErrorKind::AlreadyExists {
                crate::tr("notice.exists", &[("name", &name)])
            } else {
                crate::tr(
                    "notice.folder_failed",
                    &[("name", &name), ("error", &plain(&err))],
                )
            }),
            touched,
            created: None,
            removed: Vec::new(),
        },
    }
}

/// Common error kinds in the UI language; other kinds fall back to the OS text without its `(os error N)` suffix.
pub(crate) fn plain(err: &io::Error) -> String {
    use io::ErrorKind::*;
    let key = match err.kind() {
        NotFound => "os_error.not_found",
        PermissionDenied => "os_error.permission_denied",
        AlreadyExists => "os_error.already_exists",
        DirectoryNotEmpty => "os_error.directory_not_empty",
        StorageFull => "os_error.no_space",
        _ => "",
    };
    if !key.is_empty() {
        return crate::t(key).to_owned();
    }
    if err
        .get_ref()
        .is_some_and(|e| e.is::<fx_core::meta::TooDeep>())
    {
        return crate::t("os_error.too_deep").to_owned();
    }
    let text = err.to_string();
    match text.rsplit_once(" (os error ") {
        Some((head, _)) => head.to_owned(),
        None => text,
    }
}

/// The name of the file or folder at `path` as the user knows it, also for a path on a server.
pub fn display_name(path: &Path) -> String {
    crate::remote_paths::location_of(path).title()
}

/// Distinct parent directories, in first-seen order.
fn parents<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    paths
        .into_iter()
        .filter_map(Path::parent)
        .filter(|parent| seen.insert(parent.to_path_buf()))
        .map(Path::to_path_buf)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_names() {
        assert_eq!(validate_name(""), Err(NameError::Empty));
        assert_eq!(validate_name("   "), Err(NameError::Empty));
        assert_eq!(validate_name("."), Err(NameError::Dot));
        assert_eq!(validate_name(".."), Err(NameError::Dot));
        assert_eq!(validate_name("a/b"), Err(NameError::Separator));
        assert_eq!(validate_name("ok name.txt"), Ok(()));
        assert_eq!(validate_name("..hidden"), Ok(()));
    }

    #[test]
    fn rename_never_replaces_an_existing_entry() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();
        let err = rename_no_replace(&a, &b).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&b).unwrap(), b"b");
        rename_no_replace(&a, &dir.path().join("c")).unwrap();
        assert!(!a.exists());
    }

    #[test]
    fn unique_names_skip_taken_ones() {
        let taken = ["New folder", "New folder (2)"];
        let free = |n: &str| !taken.contains(&n);
        assert_eq!(unique_name("New folder", free), "New folder (3)");
        assert_eq!(unique_name("Other", free), "Other");
    }

    #[test]
    fn mapped_error_kinds_use_the_catalog() {
        use crate::i18n::{Language, find_in};
        for (kind, key) in [
            (io::ErrorKind::NotFound, "os_error.not_found"),
            (
                io::ErrorKind::PermissionDenied,
                "os_error.permission_denied",
            ),
            (io::ErrorKind::AlreadyExists, "os_error.already_exists"),
            (
                io::ErrorKind::DirectoryNotEmpty,
                "os_error.directory_not_empty",
            ),
            (io::ErrorKind::StorageFull, "os_error.no_space"),
        ] {
            assert_eq!(
                plain(&io::Error::from(kind)),
                find_in(Language::En, key).unwrap()
            );
            for lang in Language::CATALOGS {
                assert!(
                    crate::i18n::catalog(lang).contains_key(key),
                    "{lang:?} {key}"
                );
            }
        }
    }

    #[test]
    fn plain_translates_a_too_deep_tree_and_keeps_other_messages() {
        let deep = io::Error::other(fx_core::meta::TooDeep);
        assert_eq!(plain(&deep), crate::t("os_error.too_deep"));
        assert_eq!(plain(&io::Error::other("busy")), "busy");
    }

    #[test]
    fn plain_strips_os_error_suffix() {
        // EINVAL / ERROR_INVALID_PARAMETER: a kind with no catalog text, so the OS wording is kept.
        // Windows words its errors in the system language.
        let err = io::Error::from_raw_os_error(if cfg!(windows) { 87 } else { 22 });
        let text = plain(&err);
        assert!(!text.contains("os error") && !text.is_empty(), "{text}");
        assert!(err.to_string().starts_with(&text));
        if cfg!(unix) {
            assert_eq!(text, "Invalid argument");
        }
    }

    fn run(job: Job) -> Outcome {
        job.run()
    }

    #[test]
    fn rename_create_delete_jobs() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&a, b"").unwrap();
        run(Job::Rename {
            from: a.clone(),
            to: b.clone(),
        });
        assert!(b.exists() && !a.exists());
        let f = dir.path().join("New");
        let out = run(Job::CreateFolder { path: f.clone() });
        assert!(f.is_dir());
        assert_eq!(out.created, Some(f.clone()));
        run(Job::CreateFolder { path: f.clone() });
        let out = run(Job::Delete {
            paths: vec![b.clone(), f.clone()],
            permanent: true,
        });
        assert!(!b.exists() && !f.exists());
        assert!(!out.notice.text.is_empty());
        let out = run(Job::Delete {
            paths: vec![b],
            permanent: true,
        });
        assert!(
            out.notice.text.starts_with("Could not delete"),
            "{}",
            out.notice.text
        );
    }
}
