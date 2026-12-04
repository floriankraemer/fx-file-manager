//! [`FileSystem`] over a portable device. The shell exposes streams that belong to one apartment, so
//! bytes move through a temporary file on this machine in both directions.

use super::com::{
    Apartment, child_names, children, describe, find_child, is_folder, item_from_parsing_name,
    resolve, shell_error,
};
use crate::fs::{ByteRange, Caps, FileSystem, FsError, FsResult, FsWriter, RemoveMode, Stat};
use crate::listing::Listing;
use crate::remote_path::RemotePath;
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, IBindCtx, IStream};
use windows::Win32::UI::Shell::{
    BHID_Stream, FILEOPERATION_FLAGS, FOF_NO_UI, FOF_NOCONFIRMMKDIR, FOF_NOERRORUI,
    FOF_RENAMEONCOLLISION, FOF_SILENT, FileOperation, IFileOperation, IFileOperationProgressSink,
    IShellItem,
};
use windows::core::{HSTRING, IUnknown, PCWSTR};

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const STAGE_CHUNK: u32 = 256 * 1024;
static STAGED: AtomicU64 = AtomicU64::new(0);

/// A phone or camera, identified by the shell parsing name of its item in This PC.
pub struct PortableFs {
    device: String,
}

impl PortableFs {
    pub fn new(device: String) -> Self {
        Self { device }
    }

    fn item(&self, path: &RemotePath) -> FsResult<IShellItem> {
        resolve(&self.device, path)
    }

    fn parent_and_name(path: &RemotePath) -> FsResult<(RemotePath, String)> {
        let parent = path.parent().ok_or(FsError::Unsupported)?;
        let name = path.file_name().ok_or(FsError::Unsupported)?;
        Ok((parent, name.to_owned()))
    }

    fn ensure_free(&self, path: &RemotePath) -> FsResult<()> {
        ensure_free(&self.device, path)
    }
}

fn ensure_free(device: &str, path: &RemotePath) -> FsResult<()> {
    match resolve(device, path) {
        Ok(_) => Err(FsError::AlreadyExists),
        Err(FsError::NotFound) => Ok(()),
        Err(other) => Err(other),
    }
}

/// Without `FOF_NOCONFIRMATION` the shell would replace an item that appeared since the check; it renames the
/// newcomer instead, so a copy, rename or new folder never overwrites. [`perform_exclusive`] turns that silent
/// rename into an error.
const NEVER_OVERWRITE: FILEOPERATION_FLAGS = FILEOPERATION_FLAGS(
    FOF_SILENT.0 | FOF_NOERRORUI.0 | FOF_NOCONFIRMMKDIR.0 | FOF_RENAMEONCOLLISION.0,
);

fn operation(flags: FILEOPERATION_FLAGS) -> FsResult<IFileOperation> {
    // SAFETY: creates the shell's file operation object in this apartment.
    let op: IFileOperation =
        unsafe { CoCreateInstance(&FileOperation, None::<&IUnknown>, CLSCTX_ALL) }
            .map_err(shell_error)?;
    // SAFETY: plain call on the live object.
    unsafe { op.SetOperationFlags(flags) }.map_err(shell_error)?;
    Ok(op)
}

fn perform(op: &IFileOperation) -> FsResult<()> {
    // SAFETY: plain calls on the live object.
    unsafe { op.PerformOperations() }.map_err(shell_error)?;
    // SAFETY: plain call on the live object.
    let aborted = unsafe { op.GetAnyOperationsAborted() }.map_err(shell_error)?;
    if aborted.as_bool() {
        return Err(FsError::Protocol(
            "the device refused the operation".to_owned(),
        ));
    }
    Ok(())
}

/// Runs `op`, which must create `name` in `destination`, and fails with `AlreadyExists` instead of leaving the
/// result under another name. The shell renames on a collision (see [`NEVER_OVERWRITE`]) without saying so, so
/// a name that appears besides `name` is the renamed result, and is removed again.
fn perform_exclusive(destination: &IShellItem, name: &str, op: &IFileOperation) -> FsResult<()> {
    let before = child_names(destination)?;
    if before.contains(name) {
        return Err(FsError::AlreadyExists);
    }
    perform(op)?;
    let renamed: Vec<String> = child_names(destination)?
        .into_iter()
        .filter(|created| created != name && !before.contains(created))
        .collect();
    for stray in &renamed {
        delete_item(&find_child(destination, stray)?)?;
    }
    if renamed.is_empty() {
        return Ok(());
    }
    Err(FsError::AlreadyExists)
}

fn delete_item(item: &IShellItem) -> FsResult<()> {
    let op = operation(FOF_NO_UI)?;
    // SAFETY: plain call on a live item. Without the recycle flag the shell deletes for good.
    unsafe { op.DeleteItem(item, None::<&IFileOperationProgressSink>) }.map_err(shell_error)?;
    perform(&op)
}

fn check_removable(item: &IShellItem, mode: RemoveMode) -> FsResult<()> {
    let folder = is_folder(item);
    if mode == RemoveMode::File && folder {
        return Err(FsError::Io(io::Error::from(io::ErrorKind::IsADirectory)));
    }
    if mode == RemoveMode::EmptyDir && !folder {
        return Err(FsError::Io(io::Error::from(io::ErrorKind::NotADirectory)));
    }
    if mode == RemoveMode::EmptyDir && !children(item)?.is_empty() {
        return Err(FsError::Protocol("the folder is not empty".to_owned()));
    }
    Ok(())
}

fn staging_file() -> io::Result<(File, PathBuf)> {
    let number = STAGED.fetch_add(1, Ordering::Relaxed);
    let name = format!("fx-portable-{}-{number}", std::process::id());
    let path = std::env::temp_dir().join(name);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    Ok((file, path))
}

fn copy_stream(stream: &IStream, file: &mut File) -> FsResult<()> {
    let mut buffer = vec![0u8; STAGE_CHUNK as usize];
    loop {
        let mut read = 0u32;
        // SAFETY: `buffer` holds `STAGE_CHUNK` bytes and `read` receives the count written to it.
        let result =
            unsafe { stream.Read(buffer.as_mut_ptr().cast(), STAGE_CHUNK, Some(&mut read)) };
        result.ok().map_err(shell_error)?;
        if read == 0 {
            return Ok(());
        }
        file.write_all(&buffer[..read as usize])?;
    }
}

/// A staged copy of a device file that deletes itself when dropped.
struct StagedRead {
    file: File,
    path: PathBuf,
    remaining: Option<u64>,
}

impl Read for StagedRead {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(left) = self.remaining else {
            return self.file.read(buf);
        };
        let take = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        let read = self.file.read(&mut buf[..take])?;
        self.remaining = Some(left - read as u64);
        Ok(read)
    }
}

impl Drop for StagedRead {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Copies the file into a staging file positioned at `range.start`.
fn stage(item: &IShellItem, range: ByteRange) -> FsResult<StagedRead> {
    // SAFETY: plain interface call on a live item.
    let stream: IStream =
        unsafe { item.BindToHandler(None::<&IBindCtx>, &BHID_Stream) }.map_err(shell_error)?;
    let (file, path) = staging_file()?;
    let mut staged = StagedRead {
        file,
        path,
        remaining: range.len,
    };
    copy_stream(&stream, &mut staged.file)?;
    staged.file.seek(SeekFrom::Start(range.start))?;
    Ok(staged)
}

/// Collects the bytes of a new device file and copies them in on commit; dropping it discards them.
struct PortableWriter {
    file: File,
    staged: PathBuf,
    device: String,
    parent: RemotePath,
    name: String,
}

impl Write for PortableWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl FsWriter for PortableWriter {
    fn commit(mut self: Box<Self>) -> FsResult<()> {
        self.file.flush()?;
        let _apartment = Apartment::enter();
        let destination = resolve(&self.device, &self.parent)?;
        let source = item_from_parsing_name(&self.staged.to_string_lossy())?;
        let op = operation(NEVER_OVERWRITE)?;
        // SAFETY: plain call on live items.
        unsafe {
            op.CopyItem(
                &source,
                &destination,
                &HSTRING::from(self.name.as_str()),
                None::<&IFileOperationProgressSink>,
            )
        }
        .map_err(shell_error)?;
        perform_exclusive(&destination, &self.name, &op)
    }
}

impl Drop for PortableWriter {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.staged);
    }
}

fn listing_of(folder: &IShellItem) -> FsResult<Listing> {
    let mut listing = Listing::default();
    for child in children(folder)? {
        let info = describe(&child)?;
        listing.push(OsStr::new(&info.name), info.kind, false, 0)?;
        let entry = listing.entries.last_mut().expect("just pushed");
        entry.size = info.size;
        entry.modified = info.modified;
    }
    Ok(listing)
}

impl FileSystem for PortableFs {
    /// Whether the device accepts writes is only known when it refuses one, which then shows as an error.
    fn caps(&self) -> Caps {
        Caps {
            writable: true,
            rename: true,
            ..Caps::NONE
        }
    }

    fn list(&self, path: &RemotePath) -> FsResult<Listing> {
        let _apartment = Apartment::enter();
        let folder = self.item(path)?;
        if !is_folder(&folder) {
            return Err(FsError::Io(io::Error::from(io::ErrorKind::NotADirectory)));
        }
        listing_of(&folder)
    }

    fn stat(&self, path: &RemotePath) -> FsResult<Stat> {
        let _apartment = Apartment::enter();
        let info = describe(&self.item(path)?)?;
        Ok(Stat {
            kind: info.kind,
            size: info.size,
            modified: info.modified,
            created: None,
            mode: None,
        })
    }

    fn open_read(&self, path: &RemotePath, range: ByteRange) -> FsResult<Box<dyn Read + Send>> {
        let _apartment = Apartment::enter();
        let staged = stage(&self.item(path)?, range)?;
        Ok(Box::new(staged))
    }

    fn create_new(&self, path: &RemotePath, _len_hint: Option<u64>) -> FsResult<Box<dyn FsWriter>> {
        let _apartment = Apartment::enter();
        let (parent, name) = Self::parent_and_name(path)?;
        self.ensure_free(path)?;
        let (file, staged) = staging_file()?;
        Ok(Box::new(PortableWriter {
            file,
            staged,
            device: self.device.clone(),
            parent,
            name,
        }))
    }

    fn mkdir(&self, path: &RemotePath) -> FsResult<()> {
        let _apartment = Apartment::enter();
        let (parent, name) = Self::parent_and_name(path)?;
        self.ensure_free(path)?;
        let destination = self.item(&parent)?;
        let op = operation(NEVER_OVERWRITE)?;
        // SAFETY: plain call on live items; `name` outlives it.
        unsafe {
            op.NewItem(
                &destination,
                FILE_ATTRIBUTE_DIRECTORY,
                &HSTRING::from(name.as_str()),
                PCWSTR::null(),
                None::<&IFileOperationProgressSink>,
            )
        }
        .map_err(shell_error)?;
        perform_exclusive(&destination, &name, &op)
    }

    fn rename(&self, from: &RemotePath, to: &RemotePath) -> FsResult<()> {
        let _apartment = Apartment::enter();
        let (parent, _) = Self::parent_and_name(from)?;
        let (target_parent, name) = Self::parent_and_name(to)?;
        if parent != target_parent {
            return Err(FsError::Unsupported);
        }
        let destination = self.item(&parent)?;
        let item = self.item(from)?;
        let op = operation(NEVER_OVERWRITE)?;
        // SAFETY: plain call on a live item.
        unsafe {
            op.RenameItem(
                &item,
                &HSTRING::from(name.as_str()),
                None::<&IFileOperationProgressSink>,
            )
        }
        .map_err(shell_error)?;
        perform_exclusive(&destination, &name, &op)
    }

    fn remove(&self, path: &RemotePath, mode: RemoveMode) -> FsResult<()> {
        let _apartment = Apartment::enter();
        let item = self.item(path)?;
        check_removable(&item, mode)?;
        delete_item(&item)
    }

    fn keep_alive(&self) -> FsResult<()> {
        let _apartment = Apartment::enter();
        self.item(&RemotePath::root()).map(drop)
    }
}
