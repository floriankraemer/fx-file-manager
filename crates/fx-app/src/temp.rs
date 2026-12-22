//! The private folders holding files opened out of archives. They stay while an application may
//! still read them, and old ones are swept at the next start.

use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PREFIX: &str = "fx-open-";
const KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// A new folder only this user can read.
pub(crate) fn private_temp_dir() -> io::Result<PathBuf> {
    private_dir_in(&std::env::temp_dir())
}

fn private_dir_in(root: &Path) -> io::Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = root.join(format!("{PREFIX}{}-{n}-{nanos:x}", std::process::id()));
    // Not recursive: an existing entry of this name, planted or not, is an error.
    private_builder().create(&path)?;
    Ok(path)
}

#[cfg(unix)]
fn private_builder() -> fs::DirBuilder {
    let mut builder = fs::DirBuilder::new();
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
}

#[cfg(not(unix))]
fn private_builder() -> fs::DirBuilder {
    fs::DirBuilder::new()
}

pub(crate) fn set_read_only(file: &Path, read_only: bool) -> io::Result<()> {
    let mut permissions = fs::metadata(file)?.permissions();
    permissions.set_readonly(read_only);
    fs::set_permissions(file, permissions)
}

/// Removes a private folder together with its read-only copy.
pub(crate) fn remove(folder: &Path) {
    // Windows refuses to delete read-only files.
    if cfg!(windows) {
        make_writable(folder);
    }
    if let Err(err) = fs::remove_dir_all(folder) {
        log::debug!("cannot remove {}: {err}", folder.display());
    }
}

fn make_writable(folder: &Path) {
    let files = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()));
    for file in files {
        if let Err(err) = set_read_only(&file.path(), false) {
            log::debug!("cannot unlock {}: {err}", file.path().display());
        }
    }
}

/// Removes this user's folders of files opened out of archives more than a day ago. Touches the
/// disk: call off the UI thread.
pub fn sweep_open_temp_dirs() {
    sweep(&std::env::temp_dir(), SystemTime::now());
}

fn sweep(root: &Path, now: SystemTime) {
    let (Some(me), Ok(entries)) = (current_user(root), fs::read_dir(root)) else {
        return;
    };
    let ours = entries.flatten().filter(|e| {
        e.file_name()
            .as_encoded_bytes()
            .starts_with(PREFIX.as_bytes())
    });
    for entry in ours {
        // Does not follow links: a planted one is left alone.
        let stale = entry
            .metadata()
            .is_ok_and(|meta| owner(&meta) == me && is_stale(&meta, now));
        if stale {
            remove(&entry.path());
        }
    }
}

fn is_stale(meta: &Metadata, now: SystemTime) -> bool {
    let age = meta
        .modified()
        .ok()
        .and_then(|m| now.duration_since(m).ok());
    meta.is_dir() && age.is_some_and(|age| age > KEPT_FOR)
}

/// The owner of what this process creates, asked of the file system itself.
fn current_user(root: &Path) -> Option<u32> {
    let probe = private_dir_in(root).ok()?;
    let user = fs::metadata(&probe).ok().map(|meta| owner(&meta));
    remove(&probe);
    user
}

#[cfg(unix)]
fn owner(meta: &Metadata) -> u32 {
    std::os::unix::fs::MetadataExt::uid(meta)
}

/// The temporary folder is per user already.
#[cfg(not(unix))]
fn owner(_: &Metadata) -> u32 {
    0
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs::File;

    fn aged(path: &Path, age: Duration) {
        let dir = File::open(path).unwrap();
        dir.set_modified(SystemTime::now() - age).unwrap();
    }

    #[test]
    fn unlocking_a_folder_makes_its_files_writable_again() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("f");
        fs::write(&file, "x").unwrap();
        set_read_only(&file, true).unwrap();
        make_writable(t.path());
        assert!(!fs::metadata(&file).unwrap().permissions().readonly());
    }

    #[test]
    fn what_is_not_there_is_neither_removed_nor_swept() {
        log::set_max_level(log::LevelFilter::Trace);
        let t = tempfile::tempdir().unwrap();
        let missing = t.path().join("missing");
        remove(&missing);
        sweep(&missing, SystemTime::now());
        assert!(!missing.exists());
    }

    #[test]
    fn only_old_folders_of_ours_are_swept_and_links_are_not_followed() {
        let t = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("keep"), "k").unwrap();
        let old = 2 * KEPT_FOR;
        for name in ["fx-open-old", "fx-open-new", "other-old"] {
            let dir = t.path().join(name);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("f"), "x").unwrap();
            set_read_only(&dir.join("f"), true).unwrap();
        }
        std::os::unix::fs::symlink(outside.path(), t.path().join("fx-open-link")).unwrap();
        aged(&t.path().join("fx-open-old"), old);
        aged(&t.path().join("other-old"), old);
        aged(outside.path(), old);

        sweep(t.path(), SystemTime::now());

        let mut left: Vec<_> = fs::read_dir(t.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        left.sort();
        assert_eq!(left, ["fx-open-link", "fx-open-new", "other-old"]);
        assert!(outside.path().join("keep").exists());
    }
}
