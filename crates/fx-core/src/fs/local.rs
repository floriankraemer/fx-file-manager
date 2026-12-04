use super::{ByteRange, Caps, FileSystem, FsResult, FsWriter, RemoveMode, Stat};
use crate::list::{ListOptions, list_dir};
use crate::listing::{EntryKind, Listing, creation_time};
use crate::remote_path::RemotePath;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// This machine's disks and the archives on them, behind the common interface.
/// Listing keeps using the native fast backends of [`list_dir`].
#[derive(Clone, Copy, Debug, Default)]
pub struct LocalFs;

/// First slash components that stand for the Windows path prefixes a drive letter cannot express.
/// A drive is never named like either, so the mapping is lossless.
const UNC_ROOT: &str = "UNC";
const VERBATIM_ROOT: &str = "VERBATIM";

/// `C:\x` is `/C:/x`, `\\srv\share\x` is `/UNC/srv/share/x` and `\\?\C:\x` is `/VERBATIM/C:/x`.
fn windows_to_slash(text: &str) -> String {
    let slashed = text.replace('\\', "/");
    if let Some(rest) = slashed.strip_prefix("//?/") {
        return format!("/{VERBATIM_ROOT}/{rest}");
    }
    if let Some(rest) = slashed.strip_prefix("//") {
        return format!("/{UNC_ROOT}/{rest}");
    }
    format!("/{slashed}")
}

fn slash_to_windows(text: &str) -> String {
    let rest = text.trim_start_matches('/');
    let (head, tail) = rest.split_once('/').unwrap_or((rest, ""));
    let (prefix, body) = match head {
        VERBATIM_ROOT => (r"\\?\", tail),
        UNC_ROOT => (r"\\", tail),
        _ => ("", rest),
    };
    let path = format!("{prefix}{}", body.replace('/', "\\"));
    // A bare drive (`C:`) is relative to that drive's current folder; its root needs the separator.
    if path.ends_with(':') {
        return path + "\\";
    }
    path
}

/// Absolute slash paths map onto the local root; see [`windows_to_slash`] for Windows.
fn to_local(path: &RemotePath) -> PathBuf {
    let text = path.as_str();
    if cfg!(windows) {
        return PathBuf::from(slash_to_windows(text));
    }
    PathBuf::from(text)
}

impl LocalFs {
    /// The slash path under which this file system serves the absolute local `path`.
    pub fn remote_path(path: &Path) -> io::Result<RemotePath> {
        let invalid = |reason: String| io::Error::new(io::ErrorKind::InvalidInput, reason);
        let text = path
            .to_str()
            .ok_or_else(|| invalid("the path is not valid text".to_owned()))?;
        let slashed = if cfg!(windows) {
            windows_to_slash(text)
        } else {
            text.to_owned()
        };
        RemotePath::new(&slashed).map_err(|e| invalid(e.to_string()))
    }
}

fn kind_of(file_type: fs::FileType) -> EntryKind {
    if file_type.is_dir() {
        EntryKind::Dir
    } else if file_type.is_symlink() {
        EntryKind::Symlink
    } else if file_type.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    }
}

#[cfg(unix)]
fn mode_of(metadata: &fs::Metadata) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    Some(metadata.permissions().mode() & 0o7777)
}

#[cfg(not(unix))]
fn mode_of(_: &fs::Metadata) -> Option<u32> {
    None
}

/// Removes the file again unless committed, so an aborted write leaves nothing behind.
struct LocalWriter {
    file: File,
    path: PathBuf,
    committed: bool,
}

impl Write for LocalWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl FsWriter for LocalWriter {
    fn commit(mut self: Box<Self>) -> FsResult<()> {
        self.file.flush()?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for LocalWriter {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn remove_local(path: &Path, mode: RemoveMode) -> io::Result<()> {
    match mode {
        RemoveMode::File => fs::remove_file(path),
        RemoveMode::EmptyDir => fs::remove_dir(path),
        RemoveMode::Tree => fs::remove_dir_all(path),
    }
}

#[cfg(test)]
mod tests;

impl FileSystem for LocalFs {
    fn caps(&self) -> Caps {
        Caps::LOCAL
    }

    fn list(&self, path: &RemotePath) -> FsResult<Listing> {
        Ok(list_dir(&to_local(path), &ListOptions::default())?.listing)
    }

    fn stat(&self, path: &RemotePath) -> FsResult<Stat> {
        let metadata = fs::symlink_metadata(to_local(path))?;
        Ok(Stat {
            kind: kind_of(metadata.file_type()),
            size: Some(metadata.len()),
            modified: metadata.modified().ok(),
            created: creation_time(&metadata),
            mode: mode_of(&metadata),
        })
    }

    fn open_read(&self, path: &RemotePath, range: ByteRange) -> FsResult<Box<dyn Read + Send>> {
        let mut file = File::open(to_local(path))?;
        file.seek(SeekFrom::Start(range.start))?;
        Ok(match range.len {
            Some(len) => Box::new(file.take(len)),
            None => Box::new(file),
        })
    }

    fn create_new(&self, path: &RemotePath, _len_hint: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
        let path = to_local(path);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        Ok(Box::new(LocalWriter {
            file,
            path,
            committed: false,
        }))
    }

    fn mkdir(&self, path: &RemotePath) -> FsResult<()> {
        Ok(fs::create_dir(to_local(path))?)
    }

    fn rename(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        Ok(crate::rename_no_replace(&to_local(from), &to_local(to))?)
    }

    fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
        Ok(remove_local(&to_local(path), mode)?)
    }

    #[cfg(unix)]
    fn set_permissions(&self, path: &RemotePath, mode: u32) -> FsResult<()> {
        use std::os::unix::fs::PermissionsExt;
        Ok(fs::set_permissions(
            to_local(path),
            fs::Permissions::from_mode(mode),
        )?)
    }
}
