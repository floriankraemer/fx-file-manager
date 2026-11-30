//! Compression: written beside the target under a temporary name, then renamed into place, so an
//! existing file is never overwritten and a failed run leaves nothing behind.

use super::create_walk::{self, Found};
pub use super::create_writers::Level;
use super::create_writers::{self, ArchiveWriter};
use super::format::Format;
use super::job;
use crate::copy::progress::{ErrorOp, Progress};
use crate::copy::{Item, Shared, Transfer, rename_no_replace};
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Debug)]
pub struct CreateRequest {
    /// Files and folders to put into the root of the archive, each under its own name.
    pub sources: Vec<PathBuf>,
    /// The new archive; it must not exist.
    pub archive: PathBuf,
    pub format: Format,
    /// Ignored for plain tar.
    pub level: Level,
}

/// Compresses on a thread of its own.
pub fn compress(req: CreateRequest, notify: impl Fn() + Send + Sync + 'static) -> Transfer {
    let items = req.sources.iter().map(|src| Item {
        src: src.clone(),
        dst: req.archive.clone(),
    });
    job::spawn(items.collect(), notify, move |shared| run(&req, shared))
}

fn run(req: &CreateRequest, shared: &Arc<Shared>) -> bool {
    let Err(e) = create(req, shared) else {
        return true;
    };
    if !shared.is_cancelled() {
        log::warn!("creating {} failed: {e}", req.archive.display());
        shared.record(&req.archive, ErrorOp::Preflight, &e, false);
    }
    false
}

fn create(req: &CreateRequest, shared: &Arc<Shared>) -> io::Result<()> {
    shared.checkpoint()?;
    if fs::symlink_metadata(&req.archive).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let temp = temp_path(&req.archive)?;
    let file = File::create_new(&temp)?;
    let result =
        write(req, shared, &temp, file).and_then(|()| rename_no_replace(&temp, &req.archive));
    if result.is_err()
        && let Err(e) = fs::remove_file(&temp)
    {
        shared.record(&temp, ErrorOp::Remove, &e, false);
    }
    result
}

fn temp_path(archive: &Path) -> io::Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = archive.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let mut temp = std::ffi::OsString::from(".");
    temp.push(name);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    temp.push(format!(".{}-{n}.fx-part", std::process::id()));
    Ok(archive.with_file_name(temp))
}

fn write(req: &CreateRequest, shared: &Arc<Shared>, temp: &Path, file: File) -> io::Result<()> {
    // The temporary file is the only part of the output that exists while walking.
    let exclude = [fs::canonicalize(temp)?];
    let entries = create_walk::collect(&req.sources, &exclude, shared)?;
    shared.progress.walk_complete.store(true, Ordering::Release);
    let mut writer = create_writers::writer(req.format, req.level, file)?;
    for entry in &entries {
        shared.checkpoint()?;
        add(writer.as_mut(), entry, shared)?;
    }
    writer.finish()?.sync_all()
}

/// An entry that cannot be read or stored is reported and left out; a failure halfway through its
/// content would corrupt the archive and ends the job.
fn add(writer: &mut dyn ArchiveWriter, entry: &Found, shared: &Arc<Shared>) -> io::Result<()> {
    if entry.meta.is_file() {
        return add_file(writer, entry, shared);
    }
    let added = if entry.meta.is_dir() {
        writer.dir(entry)
    } else {
        writer.symlink(entry)
    };
    match added {
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            shared.record(&entry.path, ErrorOp::Link, &e, false);
            Ok(())
        }
        result => result,
    }
}

fn add_file(writer: &mut dyn ArchiveWriter, entry: &Found, shared: &Arc<Shared>) -> io::Result<()> {
    let file = match File::open(&entry.path) {
        Ok(file) => file,
        Err(e) => {
            shared.record(&entry.path, ErrorOp::Copy, &e, false);
            return Ok(());
        }
    };
    shared.progress.set_current(&entry.path, entry.meta.len());
    let mut content = Tracked {
        inner: BufReader::with_capacity(128 * 1024, file),
        shared,
        read: false,
    };
    match writer.file(entry, &mut content) {
        // Rejected before any content was read: only this entry is affected.
        Err(e) if !content.read && e.kind() == io::ErrorKind::InvalidData => {
            shared.record(&entry.path, ErrorOp::Copy, &e, false);
        }
        result => {
            result?;
            Progress::add(&shared.progress.files_done, 1);
        }
    }
    Ok(())
}

/// Counts progress and honours pause and cancel while a file is being read.
struct Tracked<'a, R> {
    inner: R,
    shared: &'a Shared,
    read: bool,
}

impl<R: Read> Read for Tracked<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.shared.checkpoint()?;
        self.read = true;
        let n = self.inner.read(buf)?;
        Progress::add(&self.shared.progress.bytes_done, n as u64);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(dir: &Path) -> CreateRequest {
        fs::write(dir.join("a"), vec![0; 4096]).unwrap();
        CreateRequest {
            sources: vec![dir.join("a")],
            archive: dir.join("out.zip"),
            format: Format::Zip,
            level: Level::Normal,
        }
    }

    #[test]
    fn a_cancelled_job_leaves_no_file() {
        let t = tempfile::tempdir().unwrap();
        let req = request(t.path());
        let shared = Arc::new(Shared::new(Box::new(|| {})));
        shared.cancel();
        assert!(!run(&req, &shared));
        assert_eq!(fs::read_dir(t.path()).unwrap().count(), 1);
        assert!(shared.report().is_empty());
    }

    #[test]
    fn cancel_during_a_file_stops_reading() {
        let shared = Shared::new(Box::new(|| {}));
        let mut tracked = Tracked {
            inner: io::repeat(0),
            shared: &shared,
            read: false,
        };
        let mut buf = [0; 8];
        assert_eq!(tracked.read(&mut buf).unwrap(), 8);
        shared.cancel();
        assert!(tracked.read(&mut buf).is_err());
    }
}
