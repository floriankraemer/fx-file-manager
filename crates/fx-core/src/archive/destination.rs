//! Where extracted entries land. Nothing existing is ever opened for writing or merged into, and
//! everything created is below the folders claimed here.

use super::meter;
use crate::copy::keep_both_name;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, FileTimes};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_NAME_ATTEMPTS: u32 = 10_000;
/// Bytes of folder paths one extraction remembers.
const MAX_FOLDER_BYTES: usize = 256 << 20;

/// mtime and unix mode to restore.
#[derive(Clone, Copy, Default)]
pub(super) struct Attributes {
    pub(super) mtime: Option<SystemTime>,
    pub(super) mode: Option<u32>,
}

impl Attributes {
    /// Only the rwx bits, and never writable by group or others: setuid, setgid and sticky are
    /// dropped. `keep` is always granted.
    #[cfg(unix)]
    fn apply_mode(self, path: &Path, keep: u32) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let Some(mode) = self.mode.map(|m| m & 0o755).filter(|&m| m != 0) else {
            return Ok(());
        };
        fs::set_permissions(path, fs::Permissions::from_mode(mode | keep))
    }

    #[cfg(not(unix))]
    fn apply_mode(self, path: &Path, keep: u32) -> io::Result<()> {
        // No unix modes here.
        let _ = (self.mode, path, keep);
        Ok(())
    }

    fn apply_mtime(self, file: &File) -> io::Result<()> {
        match self.mtime {
            Some(mtime) => file.set_times(FileTimes::new().set_modified(mtime)),
            None => Ok(()),
        }
    }

    pub(super) fn apply_to_file(self, file: &File, path: &Path) -> io::Result<()> {
        self.apply_mtime(file)?;
        self.apply_mode(path, 0)
    }

    fn apply_to_dir(self, path: &Path) -> io::Result<()> {
        // Windows cannot open a folder this way; its time stays that of the extraction.
        if cfg!(unix) {
            self.apply_mtime(&File::open(path)?)?;
        }
        // The owner keeps full access, so the tree can still be deleted.
        self.apply_mode(path, 0o700)
    }
}

pub(super) struct Destination {
    /// Canonical.
    root: PathBuf,
    /// Folders created or verified, by their path in the output.
    dirs: HashMap<PathBuf, PathBuf>,
    /// New entries directly below the root: removing them removes the whole output.
    claimed: Vec<PathBuf>,
    /// Applied at the end, as writing into a folder changes its mtime.
    dir_attributes: Vec<(PathBuf, Attributes)>,
    /// Folders count against the entry limit, implied ones included.
    max_folders: u64,
    folder_bytes: usize,
}

impl Destination {
    /// With `folder`, everything goes into a new folder of that name (or `name (2)`, ...) in `dest`.
    pub(super) fn new(dest: &Path, folder: Option<&OsStr>) -> io::Result<Self> {
        let mut this = Self {
            root: fs::canonicalize(dest)?,
            dirs: HashMap::new(),
            claimed: Vec::new(),
            dir_attributes: Vec::new(),
            max_folders: u64::MAX,
            folder_bytes: 0,
        };
        if let Some(name) = folder {
            this.root = this.claim_dir(name)?;
        }
        Ok(this)
    }

    pub(super) fn limit_folders(mut self, max: u64) -> Self {
        self.max_folders = max;
        self
    }

    /// A folder has no extension to keep apart: `app-1.2` becomes `app-1.2 (2)`.
    fn claim_dir(&mut self, name: &OsStr) -> io::Result<PathBuf> {
        let numbered = |n| {
            let mut candidate = name.to_os_string();
            candidate.push(format!(" ({n})"));
            candidate
        };
        Ok(self.claim(name, numbered, |p| fs::create_dir(p))?.0)
    }

    /// Creates a new entry in the root under `name`, or the next free "keep both" name.
    fn claim<T>(
        &mut self,
        name: &OsStr,
        numbered: impl Fn(u32) -> OsString,
        create: impl Fn(&Path) -> io::Result<T>,
    ) -> io::Result<(PathBuf, T)> {
        let numbered = (2..MAX_NAME_ATTEMPTS).map(numbered);
        for candidate in std::iter::once(name.to_os_string()).chain(numbered) {
            let path = self.root.join(candidate);
            match create(&path) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                result => {
                    let value = result?;
                    self.claimed.push(path.clone());
                    return Ok((path, value));
                }
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// The folder for the relative path `rel`, created as needed.
    fn dir(&mut self, rel: &Path) -> io::Result<PathBuf> {
        let (Some(parent), Some(name)) = (rel.parent(), rel.file_name()) else {
            return Ok(self.root.clone());
        };
        if let Some(path) = self.dirs.get(rel) {
            return Ok(path.clone());
        }
        let path = if parent.as_os_str().is_empty() {
            self.claim_dir(name)?
        } else {
            let path = self.dir(parent)?.join(name);
            make_dir(&path)?;
            path
        };
        self.verify(&path)?;
        // After the parents, which are counted as they appear.
        self.count_folder(rel)?;
        self.dirs.insert(rel.to_path_buf(), path.clone());
        Ok(path)
    }

    fn count_folder(&mut self, rel: &Path) -> io::Result<()> {
        self.folder_bytes += rel.as_os_str().len();
        let max = self.max_folders;
        if self.dirs.len() as u64 >= max {
            return Err(meter::limit(format!(
                "more than {max} folders (max_entries)"
            )));
        }
        if self.folder_bytes > MAX_FOLDER_BYTES {
            return Err(meter::limit("the folder names are too long".into()));
        }
        Ok(())
    }

    /// Guards against a link someone else planted while we were extracting.
    fn verify(&self, dir: &Path) -> io::Result<()> {
        if fs::canonicalize(dir)?.starts_with(&self.root) {
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the folder leads outside the destination",
        ))
    }

    pub(super) fn add_dir(&mut self, rel: &Path, attributes: Attributes) -> io::Result<()> {
        let path = self.dir(rel)?;
        self.dir_attributes.push((path, attributes));
        Ok(())
    }

    /// A new, empty file for `rel`.
    pub(super) fn create_file(&mut self, rel: &Path) -> io::Result<(File, PathBuf)> {
        let (Some(parent), Some(name)) = (rel.parent(), rel.file_name()) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        if parent.as_os_str().is_empty() {
            let numbered = |n| keep_both_name(name, n);
            let (path, file) = self.claim(name, numbered, |p| File::create_new(p))?;
            return Ok((file, path));
        }
        let path = self.dir(parent)?.join(name);
        Ok((File::create_new(&path)?, path))
    }

    /// Restores folder times and modes, deepest first. Returns what could not be restored.
    pub(super) fn finish(&mut self) -> Vec<(PathBuf, io::Error)> {
        let mut dirs = std::mem::take(&mut self.dir_attributes);
        dirs.sort_by(|a, b| b.0.cmp(&a.0));
        dirs.into_iter()
            .filter_map(|(path, a)| a.apply_to_dir(&path).err().map(|e| (path, e)))
            .collect()
    }

    /// Removes everything this extraction created.
    pub(super) fn discard(&mut self) {
        for path in self.claimed.drain(..).rev() {
            let removed = if path.is_dir() {
                fs::remove_dir_all(&path)
            } else {
                fs::remove_file(&path)
            };
            if let Err(e) = removed {
                // A claimed folder below a claimed folder is already gone.
                log::debug!("cannot remove {}: {e}", path.display());
            }
        }
    }
}

fn make_dir(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            if fs::symlink_metadata(path)?.is_dir() {
                return Ok(());
            }
            Err(e)
        }
        result => result,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn a_link_planted_in_the_output_is_not_followed() {
        let t = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let mut dest = Destination::new(t.path(), None).unwrap();
        dest.add_dir(Path::new("a"), Attributes::default()).unwrap();
        symlink(outside.path(), t.path().join("a/b")).unwrap();
        assert!(dest.create_file(Path::new("a/b/file")).is_err());
        assert!(fs::read_dir(outside.path()).unwrap().next().is_none());
    }

    #[test]
    fn existing_names_are_kept_and_discard_leaves_them() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("f.txt"), "old").unwrap();
        fs::create_dir(t.path().join("d")).unwrap();
        let mut dest = Destination::new(t.path(), None).unwrap();
        dest.create_file(Path::new("f.txt")).unwrap();
        dest.create_file(Path::new("d/inner")).unwrap();
        assert!(t.path().join("f (2).txt").exists());
        assert!(t.path().join("d (2)/inner").exists());
        dest.discard();
        let mut left: Vec<_> = fs::read_dir(t.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        left.sort();
        assert_eq!(left, ["d", "f.txt"]);
        assert_eq!(fs::read_to_string(t.path().join("f.txt")).unwrap(), "old");
    }
}
